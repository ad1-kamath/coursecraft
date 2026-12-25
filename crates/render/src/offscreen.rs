//! Offscreen CPU slide rasteriser for CourseCraft (L3).
//!
//! Produces RGBA images from slides without opening a window or needing a GPU.
//! Works in both authoring (static/editor) and player (runtime simulation) modes.

use std::collections::HashMap;

use coursecraft_course::{Course, Slide};
use coursecraft_logic::{Input, Player};
use coursecraft_media::MediaError;
use egui::epaint::{ClippedPrimitive, Primitive};
use egui::{ImageData, Pos2, Rect, TextureId, vec2};

use crate::compose::{compose_authoring, compose_object_with_theme, compose_with_layers};
use crate::font::{install_course_fonts, install_fonts};
use crate::layout::SlideTransform;
use crate::media::{MediaCache, MediaSource};
use crate::paint::{Highlight, paint};

/// Minimum allowed rendering width in pixels.
pub const MIN_RENDER_WIDTH: u32 = 16;
/// Maximum allowed rendering width in pixels.
pub const MAX_RENDER_WIDTH: u32 = 4096;
/// Default rendering width in pixels.
pub const DEFAULT_RENDER_WIDTH: u32 = 1280;
/// Maximum pixel width or height for **Save as Picture** exports.
pub const SAVE_PICTURE_MAX_SIDE: u32 = 8192;
/// Maximum total pixels for **Save as Picture** exports (32 MiPx: allows 4× on 1280×720 and 1920×1080).
pub const SAVE_PICTURE_MAX_PIXELS: u64 = 33_554_432;

/// Scale specification for **Save as Picture** PNG exports.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SavePictureSpec {
    /// Output scale factor in `0.5..=4.0` (typically `1.0`, `2.0`, or `4.0`).
    pub scale: f32,
}

impl SavePictureSpec {
    /// Validate a save-picture scale factor in `0.5..=4.0`.
    ///
    /// # Errors
    /// Returns [`RenderError::InvalidDimensions`] when `scale` is non-finite or out of range.
    pub fn new(scale: f32) -> Result<Self, RenderError> {
        if !scale.is_finite() || !(0.5..=4.0).contains(&scale) {
            return Err(RenderError::InvalidDimensions(format!(
                "save picture scale must be finite and between 0.5 and 4.0, got {scale}"
            )));
        }
        Ok(Self { scale })
    }
}

/// Tolerance, in pixel-area units, for a pixel centre lying on a triangle edge.
const EDGE_EPSILON: f32 = 1e-3;

/// Rendering mode for offscreen rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenderMode {
    /// Authoring view: static slide composition matching the editor canvas.
    #[default]
    Authoring,
    /// Player view: simulated runtime state after ticking to a timestamp.
    Player,
}

/// Options controlling offscreen slide rasterisation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderOptions {
    /// Target image width in pixels (clamped to 16..=4096, default 1280).
    pub width: u32,
    /// Rendering mode (authoring or player).
    pub mode: RenderMode,
    /// Layer IDs to compose on top of the base layer. In player mode, when this list is not
    /// empty, layers that the slide's own triggers opened are left out unless named here.
    pub layers: Vec<String>,
    /// Milliseconds to tick to in player mode (default: slide duration).
    pub at_ms: Option<u32>,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            width: DEFAULT_RENDER_WIDTH,
            mode: RenderMode::Authoring,
            layers: Vec::new(),
            at_ms: None,
        }
    }
}

/// In-memory RGBA8 image result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbaImage {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Raw unmultiplied/premultiplied RGBA pixel bytes (length is `width * height * 4`).
    pub pixels: Vec<u8>,
}

/// Errors produced during offscreen slide rendering.
#[derive(Debug)]
pub enum RenderError {
    /// The specified slide was not found in the course.
    SlideNotFound(String),
    /// The course is not valid or playable in player mode.
    NotPlayable(Vec<String>),
    /// Slide or image dimensions are invalid or hostile.
    InvalidDimensions(String),
    /// Image encoding or media decode error.
    Media(MediaError),
    /// General rendering failure.
    Other(String),
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SlideNotFound(id) => write!(f, "slide not found: {id}"),
            Self::NotPlayable(issues) => write!(f, "course is not playable: {issues:?}"),
            Self::InvalidDimensions(msg) => write!(f, "invalid dimensions: {msg}"),
            Self::Media(err) => write!(f, "media error: {err}"),
            Self::Other(msg) => write!(f, "render error: {msg}"),
        }
    }
}

impl std::error::Error for RenderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Media(err) => Some(err),
            _ => None,
        }
    }
}

impl From<MediaError> for RenderError {
    fn from(err: MediaError) -> Self {
        Self::Media(err)
    }
}

struct StoredTexture {
    width: usize,
    height: usize,
    pixels: Vec<[u8; 4]>,
    /// True when the texture was uploaded with repeat wrapping.
    repeat: bool,
}

fn apply_image_delta(
    textures: &mut HashMap<TextureId, StoredTexture>,
    id: TextureId,
    delta: &egui::epaint::ImageDelta,
) {
    let ImageData::Color(ref image) = delta.image;
    let img_w = image.size[0];
    let img_h = image.size[1];

    match delta.pos {
        None => {
            let mut pixels = Vec::with_capacity(img_w.saturating_mul(img_h));
            for c in &image.pixels {
                pixels.push([c.r(), c.g(), c.b(), c.a()]);
            }
            textures.insert(
                id,
                StoredTexture {
                    width: img_w,
                    height: img_h,
                    pixels,
                    repeat: false,
                },
            );
        }
        Some([x, y]) => {
            if let Some(tex) = textures.get_mut(&id) {
                for py in 0..img_h {
                    let dst_y = y.saturating_add(py);
                    if dst_y >= tex.height {
                        continue;
                    }
                    for px in 0..img_w {
                        let dst_x = x.saturating_add(px);
                        if dst_x >= tex.width {
                            continue;
                        }
                        if let Some(src_c) = image.pixels.get(py * img_w + px) {
                            let dst_idx = dst_y * tex.width + dst_x;
                            if let Some(dst_p) = tex.pixels.get_mut(dst_idx) {
                                *dst_p = [src_c.r(), src_c.g(), src_c.b(), src_c.a()];
                            }
                        }
                    }
                }
            }
        }
    }
}

fn sample_texture(tex: &StoredTexture, u: f32, v: f32) -> [f32; 4] {
    if tex.width == 0 || tex.height == 0 {
        return [1.0, 1.0, 1.0, 1.0];
    }
    let (u, v) = if tex.repeat {
        (u.rem_euclid(1.0), v.rem_euclid(1.0))
    } else {
        (u.clamp(0.0, 1.0), v.clamp(0.0, 1.0))
    };
    let fx = (u * tex.width as f32 - 0.5).max(0.0);
    let fy = (v * tex.height as f32 - 0.5).max(0.0);
    let x0 = (fx.floor() as usize).min(tex.width.saturating_sub(1));
    let x1 = (x0 + 1).min(tex.width.saturating_sub(1));
    let y0 = (fy.floor() as usize).min(tex.height.saturating_sub(1));
    let y1 = (y0 + 1).min(tex.height.saturating_sub(1));
    let wx = fx - fx.floor();
    let wy = fy - fy.floor();

    let get_texel = |x: usize, y: usize| -> [f32; 4] {
        let idx = y * tex.width + x;
        if let Some(p) = tex.pixels.get(idx) {
            [
                p[0] as f32 * (1.0 / 255.0),
                p[1] as f32 * (1.0 / 255.0),
                p[2] as f32 * (1.0 / 255.0),
                p[3] as f32 * (1.0 / 255.0),
            ]
        } else {
            [1.0, 1.0, 1.0, 1.0]
        }
    };

    let c00 = get_texel(x0, y0);
    let c10 = get_texel(x1, y0);
    let c01 = get_texel(x0, y1);
    let c11 = get_texel(x1, y1);

    let mut out = [0.0; 4];
    for i in 0..4 {
        let top = (1.0 - wx) * c00[i] + wx * c10[i];
        let bot = (1.0 - wx) * c01[i] + wx * c11[i];
        out[i] = (1.0 - wy) * top + wy * bot;
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn rasterise_triangle(
    v0: &egui::epaint::Vertex,
    v1: &egui::epaint::Vertex,
    v2: &egui::epaint::Vertex,
    clip_rect: Rect,
    opt_tex: Option<&StoredTexture>,
    pixels: &mut [u8],
    width: u32,
    height: u32,
) {
    let p0 = v0.pos;
    let p1 = v1.pos;
    let p2 = v2.pos;

    if !p0.x.is_finite()
        || !p0.y.is_finite()
        || !p1.x.is_finite()
        || !p1.y.is_finite()
        || !p2.x.is_finite()
        || !p2.y.is_finite()
    {
        return;
    }

    let area2 = (p1.x - p0.x) * (p2.y - p0.y) - (p1.y - p0.y) * (p2.x - p0.x);
    if area2.abs() < 1e-6 {
        return;
    }

    let (v1, v2) = if area2 < 0.0 { (v2, v1) } else { (v1, v2) };

    let (p1, p2) = (v1.pos, v2.pos);
    let min_x = p0.x.min(p1.x).min(p2.x);
    let max_x = p0.x.max(p1.x).max(p2.x);
    let min_y = p0.y.min(p1.y).min(p2.y);
    let max_y = p0.y.max(p1.y).max(p2.y);

    let clip_min_x = clip_rect.min.x.max(0.0);
    let clip_max_x = clip_rect.max.x.min(width as f32);
    let clip_min_y = clip_rect.min.y.max(0.0);
    let clip_max_y = clip_rect.max.y.min(height as f32);

    let bbox_min_x = min_x.floor().max(clip_min_x);
    let bbox_max_x = max_x.ceil().min(clip_max_x);
    let bbox_min_y = min_y.floor().max(clip_min_y);
    let bbox_max_y = max_y.ceil().min(clip_max_y);

    if bbox_min_x >= bbox_max_x || bbox_min_y >= bbox_max_y {
        return;
    }

    let x_start = bbox_min_x as usize;
    let x_end = (bbox_max_x as usize).min(width as usize);
    let y_start = bbox_min_y as usize;
    let y_end = (bbox_max_y as usize).min(height as usize);

    let width_usize = width as usize;

    // Edge values are evaluated afresh for every pixel centre in f64, in pixel-area units.
    // Stepping them across a row in f32 drifted by more than the edge tolerance on large
    // triangles (a dialog card), so a pixel centre on the shared edge of two triangles fell
    // into neither and left a one-pixel hole that showed whatever was painted below.
    let (q0x, q0y) = (f64::from(p0.x), f64::from(p0.y));
    let (q1x, q1y) = (f64::from(p1.x), f64::from(p1.y));
    let (q2x, q2y) = (f64::from(p2.x), f64::from(p2.y));
    let inv_area2 = 1.0 / ((q1x - q0x) * (q2y - q0y) - (q1y - q0y) * (q2x - q0x));
    let epsilon = f64::from(EDGE_EPSILON);
    // A pixel centre on an edge belongs to the triangle that owns that edge (the top-left
    // rule), so fills stay watertight along shared edges and a translucent one is never
    // blended twice there. Edges run p1->p2, p2->p0 and p0->p1 of the positively wound triangle.
    let owns = |ax: f64, ay: f64, bx: f64, by: f64| {
        let (dx, dy) = (bx - ax, by - ay);
        dy < 0.0 || (dy == 0.0 && dx > 0.0)
    };
    let own0 = owns(q1x, q1y, q2x, q2y);
    let own1 = owns(q2x, q2y, q0x, q0y);
    let own2 = owns(q0x, q0y, q1x, q1y);
    let covers = |e: f64, own: bool| e > epsilon || (e >= -epsilon && own);

    for y in y_start..y_end {
        let py = f64::from(y as f32 + 0.5);
        let row_offset = (y * width_usize) * 4;

        for x in x_start..x_end {
            let px = f64::from(x as f32 + 0.5);
            let e0 = (q2x - q1x) * (py - q1y) - (q2y - q1y) * (px - q1x);
            let e1 = (q0x - q2x) * (py - q2y) - (q0y - q2y) * (px - q2x);
            let e2 = (q1x - q0x) * (py - q0y) - (q1y - q0y) * (px - q0x);
            if covers(e0, own0) && covers(e1, own1) && covers(e2, own2) {
                let w0 = (e0 * inv_area2) as f32;
                let w1 = (e1 * inv_area2) as f32;
                let w2 = (e2 * inv_area2) as f32;
                let mut b0 = w0.max(0.0);
                let mut b1 = w1.max(0.0);
                let mut b2 = w2.max(0.0);
                let sum = b0 + b1 + b2;
                if sum > 0.0 {
                    let inv_sum = 1.0 / sum;
                    b0 *= inv_sum;
                    b1 *= inv_sum;
                    b2 *= inv_sum;
                }

                let c0 = v0.color;
                let c1 = v1.color;
                let c2 = v2.color;
                let vr =
                    (b0 * c0.r() as f32 + b1 * c1.r() as f32 + b2 * c2.r() as f32) * (1.0 / 255.0);
                let vg =
                    (b0 * c0.g() as f32 + b1 * c1.g() as f32 + b2 * c2.g() as f32) * (1.0 / 255.0);
                let vb =
                    (b0 * c0.b() as f32 + b1 * c1.b() as f32 + b2 * c2.b() as f32) * (1.0 / 255.0);
                let va =
                    (b0 * c0.a() as f32 + b1 * c1.a() as f32 + b2 * c2.a() as f32) * (1.0 / 255.0);

                if va > 0.0 {
                    let u = b0 * v0.uv.x + b1 * v1.uv.x + b2 * v2.uv.x;
                    let v = b0 * v0.uv.y + b1 * v1.uv.y + b2 * v2.uv.y;

                    let tex_sample = if let Some(tex) = opt_tex {
                        sample_texture(tex, u, v)
                    } else {
                        [1.0, 1.0, 1.0, 1.0]
                    };

                    let src_r = vr * tex_sample[0];
                    let src_g = vg * tex_sample[1];
                    let src_b = vb * tex_sample[2];
                    let src_a = va * tex_sample[3];

                    if src_a > 0.0 {
                        let inv_a = 1.0 - src_a;
                        let idx = row_offset + x * 4;
                        if let Some(slice) = pixels.get_mut(idx..idx + 4) {
                            let dst_r = slice[0] as f32 * (1.0 / 255.0);
                            let dst_g = slice[1] as f32 * (1.0 / 255.0);
                            let dst_b = slice[2] as f32 * (1.0 / 255.0);
                            let dst_a = slice[3] as f32 * (1.0 / 255.0);

                            let out_r = (src_r + dst_r * inv_a).clamp(0.0, 1.0);
                            let out_g = (src_g + dst_g * inv_a).clamp(0.0, 1.0);
                            let out_b = (src_b + dst_b * inv_a).clamp(0.0, 1.0);
                            let out_a = (src_a + dst_a * inv_a).clamp(0.0, 1.0);

                            slice[0] = (out_r * 255.0).round() as u8;
                            slice[1] = (out_g * 255.0).round() as u8;
                            slice[2] = (out_b * 255.0).round() as u8;
                            slice[3] = (out_a * 255.0).round() as u8;
                        }
                    }
                }
            }
        }
    }
}

/// Render an arbitrary egui UI to an in-memory RGBA pixel buffer using the CPU rasteriser.
///
/// Runs up to 6 passes until font and media textures stabilize, tessellates shapes,
/// and rasterises triangles into an RGBA pixel buffer.
///
/// `pixels_per_point` controls rasterisation scale (e.g. 1.0 or 2.0). The output
/// image dimensions are `(width * ppp) x (height * ppp)`.
///
/// If a palette has been installed via [`crate::design::apply_style`] in `setup`,
/// or if a colour is registered under `"coursecraft-clear-color"`, the background
/// buffer is initialised with that colour; otherwise it defaults to white.
///
/// # Errors
/// Returns [`RenderError::Other`] if the egui context fails to produce a valid frame.
/// Clock step when a player-mode render ticks to its time.
const RENDER_TICK_MS: u32 = 50;

pub fn render_ui(
    width: u32,
    height: u32,
    pixels_per_point: f32,
    setup: impl FnOnce(&egui::Context),
    ui: impl FnMut(&egui::Context),
) -> Result<RgbaImage, RenderError> {
    render_ui_at(width, height, pixels_per_point, None, setup, ui)
}

/// [`render_ui`] with an optional fixed input time, in seconds.
///
/// Passing a time keeps egui at that time on every internal pass so entrance
/// animations and transitions draw at the requested moment. `None` restores
/// the frame-stepped time used for still renders.
fn render_ui_at(
    width: u32,
    height: u32,
    pixels_per_point: f32,
    time: Option<f64>,
    setup: impl FnOnce(&egui::Context),
    ui: impl FnMut(&egui::Context),
) -> Result<RgbaImage, RenderError> {
    render_ui_at_bounded(
        width,
        height,
        MAX_RENDER_WIDTH,
        pixels_per_point,
        time,
        setup,
        ui,
    )
}

fn render_ui_at_bounded(
    width: u32,
    height: u32,
    max_side: u32,
    pixels_per_point: f32,
    time: Option<f64>,
    setup: impl FnOnce(&egui::Context),
    mut ui: impl FnMut(&egui::Context),
) -> Result<RgbaImage, RenderError> {
    let max_side = max_side.max(MIN_RENDER_WIDTH);
    let width = width.clamp(MIN_RENDER_WIDTH, max_side);
    let height = height.clamp(MIN_RENDER_WIDTH, max_side);
    let ppp = if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
        pixels_per_point
    } else {
        1.0
    };

    let ctx = egui::Context::default();
    ctx.set_pixels_per_point(ppp);
    install_fonts(&ctx);

    setup(&ctx);

    let screen_rect = Rect::from_min_size(Pos2::ZERO, vec2(width as f32, height as f32));
    let mut raw_input = egui::RawInput {
        screen_rect: Some(screen_rect),
        time: Some(0.0),
        predicted_dt: 1.0 / 60.0,
        max_texture_side: Some(8192),
        ..Default::default()
    };

    let mut textures: HashMap<TextureId, StoredTexture> = HashMap::new();
    let mut last_output = None;

    for frame in 0..6 {
        raw_input.time = Some(match time {
            Some(seconds) if seconds.is_finite() => seconds,
            Some(_) => 0.0,
            None => frame as f64 * 0.1,
        });
        let mut pending_fonts = false;
        let output = ctx.run_pass(raw_input.clone(), |ctx| {
            ui(ctx);
            pending_fonts = crate::font::fonts_pending_apply(ctx);
        });

        apply_texture_deltas(&ctx, &mut textures, &output.textures_delta);
        for id in &output.textures_delta.free {
            textures.remove(id);
        }

        // Windows size themselves over a few passes (a dialog measures its footer
        // first), so a still waits for at least three before it counts as settled.
        let is_stable = frame > 2 && output.textures_delta.set.is_empty() && !pending_fonts;
        let mut handled_output = output;
        handled_output.textures_delta.clear();
        last_output = Some(handled_output);
        if is_stable {
            break;
        }
    }

    let full_output = last_output.ok_or_else(|| {
        RenderError::Other("egui context failed to produce frame output".to_string())
    })?;

    Ok(rasterise_shapes(
        &ctx,
        full_output.shapes,
        &textures,
        width,
        height,
        ppp,
    ))
}

/// Scale at which a single text line is rasterised for documents such as a
/// PDF: three points per point is 216 dpi at print size.
pub const TEXT_LINE_SCALE: f32 = 3.0;
/// Most characters of one paragraph considered when wrapping a text line.
pub const MAX_TEXT_LINE_CHARS: usize = 20_000;
/// Most lines one [`TextLineRasterizer::wrap`] call returns.
pub const MAX_TEXT_LINE_LINES: usize = 4_000;
const MAX_MEASURE_CACHE: usize = 4096;

/// Media source with nothing in it, so a course's embedded faces cannot be
/// loaded (installed-font fallback still applies).
struct MissingTextMedia;

impl MediaSource for MissingTextMedia {
    fn get(&self, _src: &str) -> crate::media::MediaFetch {
        crate::media::MediaFetch::Missing
    }
}

/// One wrapped line of text, measured with the course's own fonts.
#[derive(Debug, Clone, PartialEq)]
pub struct WrappedTextLine {
    /// The line's text, in logical order.
    pub text: String,
    /// The line's width in points at its font size.
    pub width_pt: f32,
    /// Whether the paragraph this line came from reads right to left.
    pub rtl: bool,
    /// Font size in points.
    pub size: f32,
    /// Whether the line is bold.
    pub bold: bool,
}

/// A text line rasterised as greyscale pixels, cropped to its ink.
#[derive(Debug, Clone, PartialEq)]
pub struct TextLinePicture {
    /// One byte per pixel, row by row: 255 is the page, 0 is solid ink.
    pub gray: Vec<u8>,
    /// Picture width in pixels.
    pub width_px: u32,
    /// Picture height in pixels.
    pub height_px: u32,
    /// Picture width in points.
    pub width_pt: f32,
    /// Picture height in points.
    pub height_pt: f32,
    /// Distance from the picture's top edge to the text baseline, in points.
    pub baseline_from_top_pt: f32,
}

/// Rasterises single lines of text with the fonts a slide uses: the course's
/// embedded faces when they can be loaded, installed system faces, and
/// script fallback for characters no font in the chain covers.
///
/// One context is kept for the whole document, so font coverage is probed
/// once per character and measured widths stay consistent between wrapping
/// and drawing. A machine without a font for a character draws the usual
/// missing-glyph box instead of failing.
pub struct TextLineRasterizer {
    ctx: egui::Context,
    textures: HashMap<TextureId, StoredTexture>,
    course_rtl: bool,
    measure_cache: HashMap<(String, u32, bool, bool), f32>,
}

impl TextLineRasterizer {
    /// A rasterizer for `course` (when given), loading its embedded faces
    /// through `media` (missing faces when no media source is given) and
    /// installed faces through `provider` (desktop only).
    #[must_use]
    pub fn new(
        course: Option<&Course>,
        media: Option<&dyn MediaSource>,
        provider: Option<std::sync::Arc<dyn crate::font::SystemFontProvider>>,
    ) -> Self {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(1.0);
        install_fonts(&ctx);
        if let Some(provider) = provider {
            crate::font::set_system_font_provider(&ctx, Some(provider));
        }
        let missing = MissingTextMedia;
        if let Some(course) = course {
            crate::text_layout::set_text_language(&ctx, course.language.as_deref());
            crate::font::note_course_fonts(course);
            install_course_fonts(&ctx, course, media.unwrap_or(&missing));
        }
        let mut rasterizer = Self {
            ctx,
            textures: HashMap::new(),
            course_rtl: course.is_some_and(crate::chrome::course_is_rtl),
            measure_cache: HashMap::new(),
        };
        // Fonts are not available until the context has run a pass, and the
        // installed definitions apply at the start of the next one.
        rasterizer.settle_fonts();
        rasterizer
    }

    fn settle_fonts(&mut self) {
        for _ in 0..2 {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(16.0, 16.0))),
                time: Some(0.0),
                predicted_dt: 1.0 / 60.0,
                max_texture_side: Some(8192),
                ..Default::default()
            };
            let mut output = self.ctx.run_pass(raw, |_| {});
            apply_texture_deltas(&self.ctx, &mut self.textures, &output.textures_delta);
            for id in &output.textures_delta.free {
                self.textures.remove(id);
            }
            output.textures_delta.clear();
        }
    }

    fn ensure_settled(&mut self, family: &egui::FontFamily, text: &str) {
        let before = crate::font::font_epoch(&self.ctx);
        crate::font::ensure_family_coverage(&self.ctx, family, text);
        if crate::font::font_epoch(&self.ctx) != before {
            self.measure_cache.clear();
            self.settle_fonts();
        }
    }

    fn measure(&mut self, text: &str, size: f32, bold: bool, rtl: bool) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let font_id = crate::font::slide_font(&self.ctx, bold, false, size);
        self.ensure_settled(&font_id.family, text);
        let key = (text.to_owned(), size.to_bits(), bold, rtl);
        if let Some(width) = self.measure_cache.get(&key) {
            return *width;
        }
        let mut job = egui::epaint::text::LayoutJob {
            halign: egui::Align::LEFT,
            direction: if rtl {
                egui::epaint::text::TextDirection::RightToLeft
            } else {
                egui::epaint::text::TextDirection::LeftToRight
            },
            wrap: egui::epaint::text::TextWrapping {
                max_width: f32::INFINITY,
                ..Default::default()
            },
            break_on_newline: false,
            ..Default::default()
        };
        crate::text_layout::apply_text_language(&self.ctx, &mut job);
        job.append(
            text,
            0.0,
            egui::epaint::text::TextFormat {
                font_id,
                color: egui::Color32::BLACK,
                ..Default::default()
            },
        );
        let galley = self.ctx.fonts_mut(|fonts| fonts.layout_job(job));
        let width = galley.size().x;
        let width = if width.is_finite() && width > 0.0 {
            width
        } else {
            0.0
        };
        if self.measure_cache.len() >= MAX_MEASURE_CACHE {
            self.measure_cache.clear();
        }
        self.measure_cache.insert(key, width);
        width
    }

    /// Wrap `text` to `max_width_pt` at `size`, measuring with the real
    /// fonts. Paragraphs split on newlines; direction follows the text
    /// itself, inheriting the course direction for neutral paragraphs.
    pub fn wrap(
        &mut self,
        text: &str,
        size: f32,
        bold: bool,
        max_width_pt: f32,
    ) -> Vec<WrappedTextLine> {
        let size = if size.is_finite() {
            size.clamp(1.0, 200.0)
        } else {
            10.0
        };
        let max_width = if max_width_pt.is_finite() && max_width_pt > 0.0 {
            max_width_pt.min(10_000.0)
        } else {
            1.0
        };
        let space_width = self.measure(" ", size, bold, false);
        let mut out: Vec<WrappedTextLine> = Vec::new();
        let mut previous_rtl = self.course_rtl;
        for paragraph_raw in text.split('\n') {
            if out.len() >= MAX_TEXT_LINE_LINES {
                break;
            }
            let paragraph_raw = paragraph_raw.strip_suffix('\r').unwrap_or(paragraph_raw);
            let paragraph: String = paragraph_raw.chars().take(MAX_TEXT_LINE_CHARS).collect();
            let style = coursecraft_course::Paragraph::default();
            let resolved =
                crate::text_layout::resolve_paragraph_direction(&style, &paragraph, previous_rtl);
            previous_rtl = resolved.rtl;
            let rtl = resolved.rtl;
            let mut line = String::new();
            let mut line_width = 0.0f32;
            for word in paragraph.split_whitespace() {
                if out.len() >= MAX_TEXT_LINE_LINES {
                    break;
                }
                let word_width = self.measure(word, size, bold, rtl);
                if word_width > max_width {
                    if !line.is_empty() {
                        let width = self.measure(&line, size, bold, rtl);
                        out.push(WrappedTextLine {
                            text: std::mem::take(&mut line),
                            width_pt: width,
                            rtl,
                            size,
                            bold,
                        });
                        line_width = 0.0;
                    }
                    let bounds = crate::text_layout::grapheme_boundaries(word);
                    let mut start = 0usize;
                    while start < word.len() && out.len() < MAX_TEXT_LINE_LINES {
                        let mut last = start;
                        for &boundary in bounds.iter().filter(|&&b| b > start) {
                            let piece = word.get(start..boundary).unwrap_or_default();
                            if self.measure(piece, size, bold, rtl) <= max_width {
                                last = boundary;
                            } else {
                                break;
                            }
                        }
                        if last == start {
                            last = bounds
                                .iter()
                                .copied()
                                .find(|&b| b > start)
                                .unwrap_or(word.len());
                        }
                        let piece = word.get(start..last).unwrap_or_default();
                        let width = self.measure(piece, size, bold, rtl);
                        out.push(WrappedTextLine {
                            text: piece.to_owned(),
                            width_pt: width,
                            rtl,
                            size,
                            bold,
                        });
                        start = last;
                    }
                    continue;
                }
                let separator = if line.is_empty() { 0.0 } else { space_width };
                if !line.is_empty() && line_width + separator + word_width > max_width {
                    let width = self.measure(&line, size, bold, rtl);
                    out.push(WrappedTextLine {
                        text: std::mem::take(&mut line),
                        width_pt: width,
                        rtl,
                        size,
                        bold,
                    });
                    line = word.to_owned();
                    line_width = word_width;
                } else {
                    if !line.is_empty() {
                        line.push(' ');
                        line_width += space_width;
                    }
                    line.push_str(word);
                    line_width += word_width;
                }
            }
            if !line.is_empty() && out.len() < MAX_TEXT_LINE_LINES {
                let width = self.measure(&line, size, bold, rtl);
                out.push(WrappedTextLine {
                    text: line,
                    width_pt: width,
                    rtl,
                    size,
                    bold,
                });
            }
        }
        out
    }

    /// Rasterise one wrapped line at [`TEXT_LINE_SCALE`] (216 dpi).
    /// Returns `None` for a line with no ink (blank, or clipped away).
    pub fn render_line(&mut self, line: &WrappedTextLine) -> Option<TextLinePicture> {
        if line.text.trim().is_empty() || line.text.chars().count() > MAX_TEXT_LINE_CHARS {
            return None;
        }
        let size_pt = if line.size.is_finite() {
            line.size.clamp(1.0, 200.0)
        } else {
            10.0
        };
        let size_px = size_pt * TEXT_LINE_SCALE;
        let font_id = crate::font::slide_font(&self.ctx, line.bold, false, size_px);
        let direction = if line.rtl {
            egui::epaint::text::TextDirection::RightToLeft
        } else {
            egui::epaint::text::TextDirection::LeftToRight
        };
        let make_job = |font_id: egui::FontId| {
            let mut job = egui::epaint::text::LayoutJob {
                halign: egui::Align::LEFT,
                direction,
                wrap: egui::epaint::text::TextWrapping {
                    max_width: f32::INFINITY,
                    ..Default::default()
                },
                break_on_newline: false,
                ..Default::default()
            };
            job.append(
                &line.text,
                0.0,
                egui::epaint::text::TextFormat {
                    font_id,
                    color: egui::Color32::BLACK,
                    ..Default::default()
                },
            );
            job
        };
        // Measure once at print scale to size the canvas, then settle any
        // coverage faces before the first pass draws.
        self.ensure_settled(&font_id.family, &line.text);
        let mut measure_job = make_job(font_id.clone());
        crate::text_layout::apply_text_language(&self.ctx, &mut measure_job);
        let galley = self.ctx.fonts_mut(|fonts| fonts.layout_job(measure_job));
        let baseline_px = galley
            .rows
            .first()
            .and_then(|row| row.glyphs.first().map(|glyph| row.pos.y + glyph.pos.y))
            .unwrap_or(size_px);
        let pad = (size_px * 0.5).ceil();
        let canvas_w = (galley.size().x + 2.0 * pad)
            .ceil()
            .clamp(MIN_RENDER_WIDTH as f32, MAX_RENDER_WIDTH as f32) as u32;
        let canvas_h = (galley.size().y.max(size_px * 1.2) + 2.0 * pad)
            .ceil()
            .clamp(MIN_RENDER_WIDTH as f32, 1024.0) as u32;
        let screen_rect = Rect::from_min_size(Pos2::ZERO, vec2(canvas_w as f32, canvas_h as f32));
        let mut last_shapes: Option<Vec<egui::epaint::ClippedShape>> = None;
        for _pass in 0..6 {
            let raw = egui::RawInput {
                screen_rect: Some(screen_rect),
                time: Some(0.0),
                predicted_dt: 1.0 / 60.0,
                max_texture_side: Some(8192),
                ..Default::default()
            };
            let text = &line.text;
            let mut pending_fonts = false;
            let output = self.ctx.run_pass(raw, |ctx| {
                let painter = ctx.layer_painter(egui::LayerId::background());
                crate::font::ensure_family_coverage(ctx, &font_id.family, text);
                let mut job = make_job(font_id.clone());
                crate::text_layout::apply_text_language(ctx, &mut job);
                let laid = painter.layout_job(job);
                painter.galley(Pos2::new(pad, pad), laid, egui::Color32::BLACK);
                pending_fonts = crate::font::fonts_pending_apply(ctx);
            });
            let stable = output.textures_delta.set.is_empty() && !pending_fonts;
            apply_texture_deltas(&self.ctx, &mut self.textures, &output.textures_delta);
            for id in &output.textures_delta.free {
                self.textures.remove(id);
            }
            let mut output = output;
            let shapes = std::mem::take(&mut output.shapes);
            output.textures_delta.clear();
            last_shapes = Some(shapes);
            if stable {
                break;
            }
        }
        let shapes = last_shapes?;
        let image = rasterise_shapes(&self.ctx, shapes, &self.textures, canvas_w, canvas_h, 1.0);
        let mut gray: Vec<u8> = Vec::with_capacity(image.pixels.len() / 4);
        for pixel in image.pixels.as_chunks::<4>().0 {
            let luminance = (2126 * u32::from(pixel[0])
                + 7152 * u32::from(pixel[1])
                + 722 * u32::from(pixel[2]))
                / 10_000;
            gray.push(luminance.min(255) as u8);
        }
        let width = image.width.max(1) as usize;
        let (mut min_x, mut min_y) = (width, image.height as usize);
        let (mut max_x, mut max_y) = (0usize, 0usize);
        for (index, value) in gray.iter().enumerate() {
            if *value < 248 {
                let x = index % width;
                let y = index / width;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
        if min_x > max_x {
            return None;
        }
        let x0 = min_x.saturating_sub(1);
        let y0 = min_y.saturating_sub(1);
        let x1 = (max_x + 1).min(width.saturating_sub(1));
        let y1 = (max_y + 1).min((image.height as usize).saturating_sub(1));
        let crop_w = x1 + 1 - x0;
        let crop_h = y1 + 1 - y0;
        let mut cropped: Vec<u8> = Vec::with_capacity(crop_w.saturating_mul(crop_h));
        for y in y0..=y1 {
            let row_start = y.saturating_mul(width).saturating_add(x0);
            let row_end = row_start.saturating_add(crop_w).min(gray.len());
            cropped.extend_from_slice(gray.get(row_start..row_end).unwrap_or_default());
        }
        let baseline_from_top_pt = ((pad + baseline_px - y0 as f32) / TEXT_LINE_SCALE).max(0.0);
        Some(TextLinePicture {
            width_pt: crop_w as f32 / TEXT_LINE_SCALE,
            height_pt: crop_h as f32 / TEXT_LINE_SCALE,
            width_px: crop_w as u32,
            height_px: crop_h as u32,
            baseline_from_top_pt,
            gray: cropped,
        })
    }
}

fn apply_texture_deltas(
    ctx: &egui::Context,
    textures: &mut HashMap<TextureId, StoredTexture>,
    textures_delta: &egui::TexturesDelta,
) {
    for (id, deltas) in &textures_delta.set {
        for delta in deltas {
            apply_image_delta(textures, *id, delta);
        }
        if let Some(meta) = ctx.tex_manager().read().meta(*id)
            && let Some(texture) = textures.get_mut(id)
        {
            texture.repeat = meta.options.wrap_mode != egui::TextureWrapMode::ClampToEdge;
        }
    }
}

fn rasterise_shapes(
    ctx: &egui::Context,
    shapes: Vec<egui::epaint::ClippedShape>,
    textures: &HashMap<TextureId, StoredTexture>,
    width: u32,
    height: u32,
    ppp: f32,
) -> RgbaImage {
    let primitives = ctx.tessellate(shapes, ppp);

    let target_w = (width as f32 * ppp).round() as u32;
    let target_h = (height as f32 * ppp).round() as u32;
    let pixel_count = (target_w as usize).saturating_mul(target_h as usize);

    let start_color = ctx
        .data(|d| d.get_temp::<egui::Color32>(egui::Id::unique("coursecraft-clear-color")))
        .or_else(|| {
            ctx.data(|d| {
                d.get_temp::<crate::design::Palette>(egui::Id::unique("coursecraft-palette"))
                    .map(|p| p.app)
            })
        })
        .unwrap_or(egui::Color32::WHITE);

    let mut pixels = [
        start_color.r(),
        start_color.g(),
        start_color.b(),
        start_color.a(),
    ]
    .repeat(pixel_count);

    let scale_needed = (ppp - 1.0).abs() >= 1e-4;

    for ClippedPrimitive {
        clip_rect,
        primitive,
    } in primitives
    {
        let Primitive::Mesh(mesh) = primitive else {
            continue;
        };

        if !clip_rect.is_positive() {
            continue;
        }

        let opt_tex = textures.get(&mesh.texture_id);

        let final_clip_rect = if scale_needed {
            Rect::from_min_max(clip_rect.min * ppp, clip_rect.max * ppp)
        } else {
            clip_rect
        };

        for chunk in mesh.indices.as_chunks::<3>().0 {
            let Some(v0) = mesh.vertices.get(chunk[0] as usize) else {
                continue;
            };
            let Some(v1) = mesh.vertices.get(chunk[1] as usize) else {
                continue;
            };
            let Some(v2) = mesh.vertices.get(chunk[2] as usize) else {
                continue;
            };

            if scale_needed {
                let mut sv0 = *v0;
                sv0.pos = v0.pos * ppp;
                let mut sv1 = *v1;
                sv1.pos = v1.pos * ppp;
                let mut sv2 = *v2;
                sv2.pos = v2.pos * ppp;
                rasterise_triangle(
                    &sv0,
                    &sv1,
                    &sv2,
                    final_clip_rect,
                    opt_tex,
                    &mut pixels,
                    target_w,
                    target_h,
                );
            } else {
                rasterise_triangle(
                    v0,
                    v1,
                    v2,
                    final_clip_rect,
                    opt_tex,
                    &mut pixels,
                    target_w,
                    target_h,
                );
            }
        }
    }

    RgbaImage {
        width: target_w,
        height: target_h,
        pixels,
    }
}

fn apply_still_item_fixups(slide: &Slide, items: &mut [crate::compose::DrawItem]) {
    for item in items {
        if let crate::compose::Visual::Marker { pulse, .. } = &mut item.visual {
            // Offscreen renders are a single still frame: no pulse ring.
            *pulse = false;
        }
        // Offscreen renders show a timer at its full duration, even in
        // player mode where the runtime may have counted down.
        if let crate::compose::Visual::Timer { runs, .. } = &mut item.visual
            && let crate::compose::Hit::Object(id) = &item.hit
            && let Some((object, _)) = slide.object(id)
            && let coursecraft_course::ObjectKind::Timer {
                duration_ms,
                format,
                ..
            } = object.kind
            && let Some(first) = runs.first_mut()
        {
            first.text = coursecraft_course::format_timer_text(duration_ms, format);
        }
    }
}

struct VideoFrameRef {
    frame: std::sync::Weak<coursecraft_playback::VideoFrame>,
    pts_ms: u64,
    width: u32,
    height: u32,
}

impl PartialEq for VideoFrameRef {
    fn eq(&self, other: &Self) -> bool {
        self.frame.ptr_eq(&other.frame)
            && self.pts_ms == other.pts_ms
            && self.width == other.width
            && self.height == other.height
    }
}

type VideoFrameKey = (String, Option<VideoFrameRef>);

#[derive(PartialEq)]
struct FrameCacheKey {
    language: Option<String>,
    width: u32,
    height: u32,
    slide_size: (u32, u32),
    background: coursecraft_course::Color,
    theme: coursecraft_course::Theme,
    items: Vec<crate::compose::DrawItem>,
    video_frames: Vec<VideoFrameKey>,
}

/// Persistent offscreen CPU slide renderer.
///
/// Keeps one `egui::Context`, installed fonts, `MediaCache`, and uploaded
/// textures alive across frames, and returns the cached [`RgbaImage`] when
/// the composed frame and visible video frames are unchanged.
pub struct OffscreenRenderer {
    ctx: egui::Context,
    course_fonts_installed: bool,
    system_font_provider: Option<std::sync::Arc<dyn crate::font::SystemFontProvider>>,
    media_cache: MediaCache,
    textures: HashMap<TextureId, StoredTexture>,
    warmed: bool,
    last_key: Option<FrameCacheKey>,
    last_image: Option<RgbaImage>,
}

impl Default for OffscreenRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl OffscreenRenderer {
    /// Create a persistent offscreen renderer with base fonts installed.
    #[must_use]
    pub fn new() -> Self {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(1.0);
        install_fonts(&ctx);
        let mut media_cache = MediaCache::new();
        media_cache.set_svg_debounce(false);
        Self {
            ctx,
            course_fonts_installed: false,
            system_font_provider: None,
            media_cache,
            textures: HashMap::new(),
            warmed: false,
            last_key: None,
            last_image: None,
        }
    }

    /// Like [`Self::new`], with an installed-font provider (desktop only), so
    /// text no bundled or course font draws rasterises as it does on the
    /// author's machine, as [`render_slide_rgba_with_provider`] does. Only the
    /// faces the course's text asks for are loaded.
    #[must_use]
    pub fn with_system_font_provider(
        provider: Option<std::sync::Arc<dyn crate::font::SystemFontProvider>>,
    ) -> Self {
        let mut renderer = Self::new();
        renderer.system_font_provider = provider;
        renderer
    }

    /// Set (or clear) the installed-font provider for later frames. Changing
    /// it drops the cached frame and the installed course fonts, so the next
    /// frame resolves text with the new provider.
    pub fn set_system_font_provider(
        &mut self,
        provider: Option<std::sync::Arc<dyn crate::font::SystemFontProvider>>,
    ) {
        let unchanged = match (&self.system_font_provider, &provider) {
            (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if unchanged {
            return;
        }
        self.system_font_provider = provider;
        self.course_fonts_installed = false;
        self.last_key = None;
        self.last_image = None;
        self.warmed = false;
    }

    /// Render a live player's current slide to an RGBA image, reusing cached
    /// context, fonts, textures, and unchanged frames across calls.
    ///
    /// # Errors
    /// Returns [`RenderError::SlideNotFound`] if the player has no current slide,
    /// [`RenderError::InvalidDimensions`] if slide or target dimensions are
    /// non-positive, or [`RenderError::Other`] if egui produces no frame output.
    pub fn render_player(
        &mut self,
        player: &Player<'_>,
        width: u32,
        overlay: &[crate::compose::DrawItem],
        source: &dyn MediaSource,
        time: Option<f64>,
    ) -> Result<&RgbaImage, RenderError> {
        let course = player.course();
        let slide = player.current_slide().ok_or_else(|| {
            RenderError::SlideNotFound(format!("slide index {}", player.state().slide))
        })?;

        let slide_w = course.slide_size.w as f32;
        let slide_h = course.slide_size.h as f32;
        if slide_w <= 0.0 || slide_h <= 0.0 || !slide_w.is_finite() || !slide_h.is_finite() {
            return Err(RenderError::InvalidDimensions(format!(
                "invalid course slide dimensions: {slide_w}x{slide_h}"
            )));
        }

        let width = width.clamp(MIN_RENDER_WIDTH, MAX_RENDER_WIDTH);
        let height = ((width as f32 * slide_h / slide_w).round() as u32)
            .clamp(MIN_RENDER_WIDTH, MAX_RENDER_WIDTH);

        let screen_rect = Rect::from_min_size(Pos2::ZERO, vec2(width as f32, height as f32));
        let transform = SlideTransform::fit(screen_rect, course.slide_size).ok_or_else(|| {
            RenderError::InvalidDimensions(format!("cannot fit slide in {width}x{height}"))
        })?;

        let mut items = compose_with_layers(player, None);
        if !overlay.is_empty() {
            items.extend(overlay.iter().cloned());
        }
        apply_still_item_fixups(slide, &mut items);

        let mut video_frames = Vec::new();
        for item in &items {
            if let crate::compose::Visual::Video {
                new_window: false, ..
            } = &item.visual
                && let crate::compose::Hit::Object(object_id) = &item.hit
            {
                let frame_key = source.video_frame(object_id).map(|f| VideoFrameRef {
                    frame: std::sync::Arc::downgrade(&f),
                    pts_ms: f.pts_ms,
                    width: f.width,
                    height: f.height,
                });
                video_frames.push((object_id.clone(), frame_key));
            }
        }

        let key = FrameCacheKey {
            language: course
                .language
                .as_deref()
                .and_then(coursecraft_course::normalize_language_tag),
            width,
            height,
            slide_size: (course.slide_size.w, course.slide_size.h),
            background: course.slide_background(slide).clone(),
            theme: course.theme.clone(),
            items,
            video_frames,
        };

        let cache_hit = self.last_key.as_ref() == Some(&key) && self.last_image.is_some();
        if !cache_hit {
            let image = self.render_uncached(
                course,
                slide,
                width,
                height,
                screen_rect,
                &transform,
                &key.items,
                source,
                time,
            )?;
            self.last_key = Some(key);
            self.last_image = Some(image);
        }

        self.last_image
            .as_ref()
            .ok_or_else(|| RenderError::Other("missing cached offscreen image".to_string()))
    }

    #[allow(clippy::too_many_arguments)]
    fn render_uncached(
        &mut self,
        course: &Course,
        slide: &Slide,
        width: u32,
        height: u32,
        screen_rect: Rect,
        transform: &SlideTransform,
        items: &[crate::compose::DrawItem],
        source: &dyn MediaSource,
        time: Option<f64>,
    ) -> Result<RgbaImage, RenderError> {
        if !self.course_fonts_installed {
            if self.system_font_provider.is_some() {
                crate::font::set_system_font_provider(&self.ctx, self.system_font_provider.clone());
            }
            install_course_fonts(&self.ctx, course, source);
            self.course_fonts_installed = true;
        }
        crate::text_layout::set_text_language(&self.ctx, course.language.as_deref());
        self.media_cache.begin_frame();

        let mut raw_input = egui::RawInput {
            screen_rect: Some(screen_rect),
            time: Some(0.0),
            predicted_dt: 1.0 / 60.0,
            max_texture_side: Some(8192),
            ..Default::default()
        };

        let mut free_ids = Vec::new();
        let mut last_shapes = None;

        for frame in 0..6 {
            raw_input.time = Some(match time {
                Some(seconds) if seconds.is_finite() => seconds,
                Some(_) => 0.0,
                None => frame as f64 * 0.1,
            });
            let mut pending_fonts = false;
            let mut output = self.ctx.run_pass(raw_input.clone(), |ctx| {
                let mut adjusted;
                let paint_items = if slide.question.is_some() {
                    adjusted = items.to_vec();
                    crate::adjust_question_prompt_layout(
                        ctx,
                        &mut adjusted,
                        slide,
                        Some(&course.theme),
                        course.slide_size,
                    );
                    adjusted.as_slice()
                } else {
                    items
                };
                let painter = ctx.layer_painter(egui::LayerId::background());
                paint(
                    &painter,
                    transform,
                    paint_items,
                    Highlight::default(),
                    Some((&mut self.media_cache, source)),
                    Some(&course.theme),
                    Some(course.slide_background(slide)),
                );
                pending_fonts = crate::font::fonts_pending_apply(ctx);
            });

            apply_texture_deltas(&self.ctx, &mut self.textures, &output.textures_delta);
            free_ids.extend(output.textures_delta.free.iter().copied());

            let is_stable = (self.warmed || frame > 0)
                && output.textures_delta.set.is_empty()
                && !pending_fonts;
            output.textures_delta.clear();
            last_shapes = Some(output.shapes);
            if is_stable {
                self.warmed = true;
                break;
            }
        }

        let shapes = last_shapes.ok_or_else(|| {
            RenderError::Other("egui context failed to produce frame output".to_string())
        })?;
        let image = rasterise_shapes(&self.ctx, shapes, &self.textures, width, height, 1.0);
        for id in free_ids {
            self.textures.remove(&id);
        }
        Ok(image)
    }
}

/// Render a slide to an in-memory RGBA pixel buffer using the CPU rasteriser.
///
/// In authoring mode, static items and question previews are composed directly,
/// with requested `opts.layers` composed on top (non-dimmed).
/// In player mode, interactive simulation runs up to `opts.at_ms` (clamped to slide
/// duration), and requested layers that are not already active are composed on top.
///
/// The provided `media` source should return assets synchronously for offscreen use.
///
/// # Errors
/// Returns [`RenderError::SlideNotFound`] if `slide_id` is not present,
/// [`RenderError::NotPlayable`] if player mode is requested on an unplayable course,
/// or [`RenderError::InvalidDimensions`] if slide or target dimensions are non-positive.
pub fn render_slide_rgba(
    course: &Course,
    slide_id: &str,
    opts: &RenderOptions,
    media: &dyn MediaSource,
) -> Result<RgbaImage, RenderError> {
    render_slide_rgba_with_provider(course, slide_id, opts, media, None)
}

/// Like [`render_slide_rgba`], with an installed-font provider (desktop
/// only) so text no bundled or course font draws still shows in the render,
/// as it does on the author's machine. `None` keeps the bundled-only look.
///
/// # Errors
/// As [`render_slide_rgba`].
pub fn render_slide_rgba_with_provider(
    course: &Course,
    slide_id: &str,
    opts: &RenderOptions,
    media: &dyn MediaSource,
    provider: Option<std::sync::Arc<dyn crate::font::SystemFontProvider>>,
) -> Result<RgbaImage, RenderError> {
    let slide = course
        .slide(slide_id)
        .ok_or_else(|| RenderError::SlideNotFound(slide_id.to_string()))?;

    let slide_w = course.slide_size.w as f32;
    let slide_h = course.slide_size.h as f32;
    if slide_w <= 0.0 || slide_h <= 0.0 || !slide_w.is_finite() || !slide_h.is_finite() {
        return Err(RenderError::InvalidDimensions(format!(
            "invalid course slide dimensions: {slide_w}x{slide_h}"
        )));
    }

    if opts.mode == RenderMode::Player {
        let play = course.for_play();
        let mut player = Player::new(&play).map_err(|issues| {
            RenderError::NotPlayable(
                issues
                    .into_iter()
                    .map(|i| format!("{}: {}", i.path, i.message))
                    .collect(),
            )
        })?;
        player.handle(&Input::Start);
        // Author navigation: the learner's menu gates must not pick another slide.
        player.handle(&Input::Jump {
            slide: slide_id.to_string(),
        });

        let duration = slide.duration_ms;
        let target_ms = opts.at_ms.unwrap_or(duration).min(duration);
        // Step like a playing player does: a path or animation a trigger starts
        // part-way through then runs for the time that is left.
        let mut at = 0;
        while at < target_ms {
            let step = (target_ms - at).min(RENDER_TICK_MS);
            player.handle(&Input::Tick { ms: step });
            at += step;
        }

        let forced = (!opts.layers.is_empty()).then_some(opts.layers.as_slice());
        return render_player_rgba_with(&player, opts.width, &[], forced, media, None, provider);
    }

    let mut items = compose_authoring(course, slide, None);
    for layer_id in &opts.layers {
        if let Some(layer) = slide.layer(layer_id) {
            for obj in &layer.objects {
                if let Some(mut item) =
                    compose_object_with_theme(obj, &obj.initial_state, Some(&course.theme))
                {
                    item.dimmed = obj.initial_state == "hidden";
                    items.push(item);
                }
            }
        }
    }
    render_items_rgba_with_provider(course, slide, opts.width, items, media, None, provider)
}

/// Render a live player's current slide to an in-memory RGBA pixel buffer.
///
/// Variables are substituted and object states applied exactly as the player
/// shows them. Items whose hit is an object id in `exclude` are left out, so a
/// certificate's Print button can print the slide without itself.
///
/// `time` is the input time in seconds egui sees, so entrance animations and
/// transitions draw at that moment. `None` keeps the still-render behaviour.
///
/// # Errors
/// Returns [`RenderError::SlideNotFound`] if the player has no current slide,
/// or [`RenderError::InvalidDimensions`] if the slide or target dimensions are
/// non-positive.
pub fn render_player_rgba(
    player: &Player<'_>,
    width: u32,
    exclude: &[String],
    media: &dyn MediaSource,
    time: Option<f64>,
) -> Result<RgbaImage, RenderError> {
    render_player_rgba_with(player, width, exclude, None, media, time, None)
}

/// Like [`render_player_rgba`], with an installed-font provider (desktop
/// only), so text no bundled or course font draws rasterises as it does on
/// the author's machine.
///
/// # Errors
/// As [`render_player_rgba`].
pub fn render_player_rgba_with_provider(
    player: &Player<'_>,
    width: u32,
    exclude: &[String],
    media: &dyn MediaSource,
    time: Option<f64>,
    provider: Option<std::sync::Arc<dyn crate::font::SystemFontProvider>>,
) -> Result<RgbaImage, RenderError> {
    render_player_rgba_with(player, width, exclude, None, media, time, provider)
}

fn render_player_rgba_with(
    player: &Player<'_>,
    width: u32,
    exclude: &[String],
    forced_layers: Option<&[String]>,
    media: &dyn MediaSource,
    time: Option<f64>,
    provider: Option<std::sync::Arc<dyn crate::font::SystemFontProvider>>,
) -> Result<RgbaImage, RenderError> {
    let course = player.course();
    let slide = player.current_slide().ok_or_else(|| {
        RenderError::SlideNotFound(format!("slide index {}", player.state().slide))
    })?;

    let mut items = compose_with_layers(player, forced_layers);
    if !exclude.is_empty() {
        items.retain(|item| match &item.hit {
            crate::compose::Hit::Object(id) => !exclude.iter().any(|excluded| {
                excluded == id || player.interactive_group_of(excluded) == Some(id.as_str())
            }),
            _ => true,
        });
    }
    render_items_rgba_with_provider(course, slide, width, items, media, time, provider)
}

/// Apply the still-frame marker and timer fixes, then rasterise `items`.
/// Kept for tests; production paths go through the provider-aware form.
#[allow(dead_code)]
pub(crate) fn render_items_rgba(
    course: &Course,
    slide: &Slide,
    width: u32,
    items: Vec<crate::compose::DrawItem>,
    media: &dyn MediaSource,
    time: Option<f64>,
) -> Result<RgbaImage, RenderError> {
    render_items_rgba_with_provider(course, slide, width, items, media, time, None)
}

/// [`render_items_rgba`] with an installed-font provider registered on the
/// render context before the course fonts install.
fn render_items_rgba_with_provider(
    course: &Course,
    slide: &Slide,
    width: u32,
    mut items: Vec<crate::compose::DrawItem>,
    media: &dyn MediaSource,
    time: Option<f64>,
    provider: Option<std::sync::Arc<dyn crate::font::SystemFontProvider>>,
) -> Result<RgbaImage, RenderError> {
    let slide_w = course.slide_size.w as f32;
    let slide_h = course.slide_size.h as f32;
    if slide_w <= 0.0 || slide_h <= 0.0 || !slide_w.is_finite() || !slide_h.is_finite() {
        return Err(RenderError::InvalidDimensions(format!(
            "invalid course slide dimensions: {slide_w}x{slide_h}"
        )));
    }

    let width = width.clamp(MIN_RENDER_WIDTH, MAX_RENDER_WIDTH);
    let height = ((width as f32 * slide_h / slide_w).round() as u32)
        .clamp(MIN_RENDER_WIDTH, MAX_RENDER_WIDTH);

    let screen_rect = Rect::from_min_size(Pos2::ZERO, vec2(width as f32, height as f32));
    let transform = SlideTransform::fit(screen_rect, course.slide_size).ok_or_else(|| {
        RenderError::InvalidDimensions(format!("cannot fit slide in {width}x{height}"))
    })?;

    let mut media_cache = MediaCache::new();
    apply_still_item_fixups(slide, &mut items);
    render_ui_at(
        width,
        height,
        1.0,
        time,
        |ctx| {
            if provider.is_some() {
                crate::font::set_system_font_provider(ctx, provider.clone());
            }
            crate::text_layout::set_text_language(ctx, course.language.as_deref());
            install_course_fonts(ctx, course, media);
        },
        |ctx| {
            let mut adjusted;
            let paint_items = if slide.question.is_some() {
                adjusted = items.clone();
                crate::adjust_question_prompt_layout(
                    ctx,
                    &mut adjusted,
                    slide,
                    Some(&course.theme),
                    course.slide_size,
                );
                adjusted.as_slice()
            } else {
                items.as_slice()
            };
            let painter = ctx.layer_painter(egui::LayerId::background());
            paint(
                &painter,
                &transform,
                paint_items,
                Highlight::default(),
                Some((&mut media_cache, media)),
                Some(&course.theme),
                Some(course.slide_background(slide)),
            );
        },
    )
}

/// Rasterise a group's items into a tight transparent RGBA buffer for unified
/// group opacity so overlapping children never show through each other mid-fade.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_group_to_rgba(
    outer_ctx: &egui::Context,
    t: &SlideTransform,
    bounds: Rect,
    pixel_w: u32,
    pixel_h: u32,
    items: &[crate::compose::DrawItem],
    highlight: Highlight,
    media_source: Option<&dyn MediaSource>,
    theme: Option<&coursecraft_course::Theme>,
    slide_bg: Option<&coursecraft_course::Color>,
    offset: (f32, f32),
) -> Option<RgbaImage> {
    let pixel_w = pixel_w.clamp(1, 2048);
    let pixel_h = pixel_h.clamp(1, 2048);
    let buf_w = pixel_w.max(MIN_RENDER_WIDTH);
    let buf_h = pixel_h.max(MIN_RENDER_WIDTH);
    let zoom_x = pixel_w as f32 / bounds.width().max(1e-4);
    let zoom_y = pixel_h as f32 / bounds.height().max(1e-4);
    let zoom = zoom_x.min(zoom_y);
    let off_slide_rect = Rect::from_min_size(
        ((t.slide_rect().min - bounds.min) * zoom).to_pos2(),
        t.slide_rect().size() * zoom,
    );
    let off_t = SlideTransform::from_parts(t.scale() * zoom, off_slide_rect, t.slide_size());
    let font_defs = crate::font::active_font_defs(outer_ctx);
    let outer_language = crate::text_layout::text_language(outer_ctx);
    let local_items: Vec<crate::compose::DrawItem> = items
        .iter()
        .map(|it| {
            let mut c = it.clone();
            c.group_anim = None;
            // The outer painter draws the card upright after compositing the group.
            if let crate::compose::Visual::Marker { open, .. } = &mut c.visual {
                *open = false;
            }
            c
        })
        .collect();
    let mut local_cache = MediaCache::new();
    let img = render_ui_at(
        buf_w,
        buf_h,
        1.0,
        None,
        |ctx| {
            ctx.data_mut(|d| {
                d.insert_temp(
                    egui::Id::unique("coursecraft-clear-color"),
                    egui::Color32::TRANSPARENT,
                );
            });
            crate::text_layout::set_text_language(ctx, outer_language.as_deref());
            crate::font::install_line_breaker(ctx);
            if let Some(defs) = &font_defs {
                crate::font::set_fonts_and_track(ctx, (**defs).clone(), "inter_regular");
            } else {
                install_fonts(ctx);
            }
        },
        |ctx| {
            let painter = ctx
                .layer_painter(egui::LayerId::background())
                .with_clip_rect(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(pixel_w as f32, pixel_h as f32),
                ));
            let media_arg = media_source.map(|src| (&mut local_cache, src));
            crate::paint::paint_items_with_clip(
                &painter,
                &off_t,
                &local_items,
                highlight.clone(),
                media_arg,
                theme,
                slide_bg,
                offset,
                crate::paint::PaintClip::Painter,
            );
        },
    )
    .ok()?;
    if buf_w == pixel_w && buf_h == pixel_h {
        return Some(img);
    }
    let mut cropped = vec![0u8; pixel_w as usize * pixel_h as usize * 4];
    for y in 0..pixel_h as usize {
        let src_start = y * buf_w as usize * 4;
        let dst_start = y * pixel_w as usize * 4;
        let row_bytes = pixel_w as usize * 4;
        if let (Some(src), Some(dst)) = (
            img.pixels.get(src_start..src_start + row_bytes),
            cropped.get_mut(dst_start..dst_start + row_bytes),
        ) {
            dst.copy_from_slice(src);
        }
    }
    Some(RgbaImage {
        width: pixel_w,
        height: pixel_h,
        pixels: cropped,
    })
}

/// Convert premultiplied RGBA pixels to straight (unpremultiplied) RGBA for PNG encoding.
pub(crate) fn unpremultiply_rgba(pixels: &mut [u8]) {
    for px in pixels.as_chunks_mut::<4>().0 {
        let a = px[3];
        if a == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        } else if a < 255 {
            let a32 = u32::from(a);
            let half = a32 / 2;
            px[0] = ((u32::from(px[0]) * 255 + half) / a32).min(255) as u8;
            px[1] = ((u32::from(px[1]) * 255 + half) / a32).min(255) as u8;
            px[2] = ((u32::from(px[2]) * 255 + half) / a32).min(255) as u8;
        }
    }
}

fn crop_rgba_image(img: RgbaImage, width: u32, height: u32) -> RgbaImage {
    if img.width == width && img.height == height {
        return img;
    }
    let mut cropped = vec![0u8; width as usize * height as usize * 4];
    let row_bytes = width as usize * 4;
    for y in 0..height as usize {
        let src_start = y * img.width as usize * 4;
        let dst_start = y * width as usize * 4;
        if let (Some(src), Some(dst)) = (
            img.pixels.get(src_start..src_start + row_bytes),
            cropped.get_mut(dst_start..dst_start + row_bytes),
        ) {
            dst.copy_from_slice(src);
        }
    }
    RgbaImage {
        width,
        height,
        pixels: cropped,
    }
}

fn validate_save_picture_size(raw_w: f32, raw_h: f32) -> Result<(u32, u32), RenderError> {
    if !raw_w.is_finite() || !raw_h.is_finite() || raw_w < 1.0 || raw_h < 1.0 {
        return Err(RenderError::InvalidDimensions(format!(
            "invalid picture dimensions: {raw_w}x{raw_h}"
        )));
    }
    if raw_w > SAVE_PICTURE_MAX_SIDE as f32 || raw_h > SAVE_PICTURE_MAX_SIDE as f32 {
        return Err(RenderError::InvalidDimensions(format!(
            "picture size {}×{} exceeds the {SAVE_PICTURE_MAX_SIDE}px side cap ({SAVE_PICTURE_MAX_PIXELS} pixels max); try a lower scale such as 1× or 2×",
            raw_w as u64, raw_h as u64
        )));
    }
    let w = raw_w as u32;
    let h = raw_h as u32;
    let pixels = u64::from(w).saturating_mul(u64::from(h));
    if pixels > SAVE_PICTURE_MAX_PIXELS {
        return Err(RenderError::InvalidDimensions(format!(
            "picture size {w}×{h} ({pixels} pixels) exceeds the {SAVE_PICTURE_MAX_PIXELS} pixel cap; try a lower scale such as 1× or 2×"
        )));
    }
    Ok((w, h))
}

fn expand_selected_object_ids(
    slide: &Slide,
    layer_id: Option<&str>,
    object_ids: &[String],
) -> std::collections::HashSet<String> {
    let mut selected: std::collections::HashSet<String> = object_ids.iter().cloned().collect();
    let objects: &[coursecraft_course::Object] = match layer_id.and_then(|id| slide.layer(id)) {
        Some(layer) => &layer.objects,
        None => &slide.objects,
    };
    for obj in objects {
        if let Some(gid) = obj.group.as_deref()
            && selected.contains(gid)
        {
            selected.insert(obj.id.clone());
        }
    }
    selected
}

/// Render an entire slide (with its background, clipped to slide bounds) as PNG bytes.
///
/// # Errors
/// Returns [`RenderError::InvalidDimensions`] if `scale`, slide dimensions, or the output
/// pixel count exceed [`SAVE_PICTURE_MAX_SIDE`] / [`SAVE_PICTURE_MAX_PIXELS`], or
/// [`RenderError::Media`] if PNG encoding fails.
pub fn render_slide_picture_png(
    course: &Course,
    slide: &Slide,
    media: &dyn MediaSource,
    scale: f32,
) -> Result<Vec<u8>, RenderError> {
    render_slide_picture_png_with_provider(course, slide, media, scale, None)
}

/// Like [`render_slide_picture_png`], with an installed-font provider (desktop
/// only), so the saved picture draws the installed faces the editor shows.
///
/// # Errors
/// As [`render_slide_picture_png`].
pub fn render_slide_picture_png_with_provider(
    course: &Course,
    slide: &Slide,
    media: &dyn MediaSource,
    scale: f32,
    provider: Option<std::sync::Arc<dyn crate::font::SystemFontProvider>>,
) -> Result<Vec<u8>, RenderError> {
    let spec = SavePictureSpec::new(scale)?;
    let slide_w = course.slide_size.w as f32;
    let slide_h = course.slide_size.h as f32;
    if slide_w <= 0.0 || slide_h <= 0.0 || !slide_w.is_finite() || !slide_h.is_finite() {
        return Err(RenderError::InvalidDimensions(format!(
            "invalid course slide dimensions: {slide_w}x{slide_h}"
        )));
    }
    let (pixel_w, pixel_h) = validate_save_picture_size(
        (slide_w * spec.scale).round(),
        (slide_h * spec.scale).round(),
    )?;
    let buf_w = pixel_w.max(MIN_RENDER_WIDTH);
    let buf_h = pixel_h.max(MIN_RENDER_WIDTH);
    let target_rect = Rect::from_min_size(Pos2::ZERO, vec2(pixel_w as f32, pixel_h as f32));
    let transform = SlideTransform::from_parts(spec.scale, target_rect, vec2(slide_w, slide_h));

    let mut items = compose_authoring(course, slide, None);
    apply_still_item_fixups(slide, &mut items);

    let mut media_cache = MediaCache::new();
    let img = render_ui_at_bounded(
        buf_w,
        buf_h,
        SAVE_PICTURE_MAX_SIDE,
        1.0,
        None,
        |ctx| {
            if provider.is_some() {
                crate::font::set_system_font_provider(ctx, provider.clone());
            }
            crate::text_layout::set_text_language(ctx, course.language.as_deref());
            install_course_fonts(ctx, course, media);
        },
        |ctx| {
            let mut adjusted;
            let paint_items = if slide.question.is_some() {
                adjusted = items.clone();
                crate::adjust_question_prompt_layout(
                    ctx,
                    &mut adjusted,
                    slide,
                    Some(&course.theme),
                    course.slide_size,
                );
                adjusted.as_slice()
            } else {
                items.as_slice()
            };
            let painter = ctx
                .layer_painter(egui::LayerId::background())
                .with_clip_rect(target_rect);
            paint(
                &painter,
                &transform,
                paint_items,
                Highlight::default(),
                Some((&mut media_cache, media)),
                Some(&course.theme),
                Some(course.slide_background(slide)),
            );
        },
    )?;
    let img = crop_rgba_image(img, pixel_w, pixel_h);
    encode_png(&img)
}

/// Render selected objects (or a group) on a transparent background, tightly cropped to their
/// drawn bounds (including shadow, glow, outline, reflection, frame, 3-D tilt, and rotation),
/// as straight-alpha PNG bytes.
///
/// # Errors
/// Returns [`RenderError::InvalidDimensions`] if `scale`, slide dimensions, selection, or the
/// output pixel count exceed [`SAVE_PICTURE_MAX_SIDE`] / [`SAVE_PICTURE_MAX_PIXELS`], or
/// [`RenderError::Media`] if PNG encoding fails.
pub fn render_objects_picture_png(
    course: &Course,
    slide: &Slide,
    layer_id: Option<&str>,
    object_ids: &[String],
    active_state: Option<(&str, &str)>,
    media: &dyn MediaSource,
    scale: f32,
) -> Result<Vec<u8>, RenderError> {
    render_objects_picture_png_with_provider(
        course,
        slide,
        layer_id,
        object_ids,
        active_state,
        media,
        scale,
        None,
    )
}

/// Like [`render_objects_picture_png`], with an installed-font provider
/// (desktop only), so the saved picture draws the installed faces the editor
/// shows.
///
/// # Errors
/// As [`render_objects_picture_png`].
#[allow(clippy::too_many_arguments)]
pub fn render_objects_picture_png_with_provider(
    course: &Course,
    slide: &Slide,
    layer_id: Option<&str>,
    object_ids: &[String],
    active_state: Option<(&str, &str)>,
    media: &dyn MediaSource,
    scale: f32,
    provider: Option<std::sync::Arc<dyn crate::font::SystemFontProvider>>,
) -> Result<Vec<u8>, RenderError> {
    let spec = SavePictureSpec::new(scale)?;
    let slide_w = course.slide_size.w as f32;
    let slide_h = course.slide_size.h as f32;
    if slide_w <= 0.0 || slide_h <= 0.0 || !slide_w.is_finite() || !slide_h.is_finite() {
        return Err(RenderError::InvalidDimensions(format!(
            "invalid course slide dimensions: {slide_w}x{slide_h}"
        )));
    }
    let selected_ids = expand_selected_object_ids(slide, layer_id, object_ids);
    if selected_ids.is_empty() {
        return Err(RenderError::InvalidDimensions(
            "no objects selected for Save as Picture".to_string(),
        ));
    }

    let ov = crate::compose::AuthoringPreviewOverride {
        active_state,
        ..crate::compose::AuthoringPreviewOverride::default()
    };
    let mut items = crate::compose::compose_authoring_layers_with_override(
        course,
        slide,
        layer_id,
        &[],
        false,
        layer_id.is_none(),
        &ov,
    );
    items.retain(|item| match &item.hit {
        crate::compose::Hit::Object(id) => selected_ids.contains(id),
        _ => false,
    });
    if items.is_empty() {
        return Err(RenderError::InvalidDimensions(
            "no drawable objects selected for Save as Picture".to_string(),
        ));
    }
    apply_still_item_fixups(slide, &mut items);

    let identity_rect = Rect::from_min_size(Pos2::ZERO, vec2(slide_w, slide_h));
    let identity_t = SlideTransform::from_parts(1.0, identity_rect, vec2(slide_w, slide_h));
    let raw_bounds =
        crate::paint::items_drawn_bounds(&identity_t, &items, (0.0, 0.0)).ok_or_else(|| {
            RenderError::InvalidDimensions("selected objects have no visible bounds".to_string())
        })?;
    let margin_slide = 2.0 / spec.scale;
    let bounds = raw_bounds.expand(margin_slide);
    let (pixel_w, pixel_h) = validate_save_picture_size(
        (bounds.width() * spec.scale).ceil(),
        (bounds.height() * spec.scale).ceil(),
    )?;
    let buf_w = pixel_w.max(MIN_RENDER_WIDTH);
    let buf_h = pixel_h.max(MIN_RENDER_WIDTH);

    let off_slide_rect = Rect::from_min_size(
        Pos2::new(-bounds.min.x * spec.scale, -bounds.min.y * spec.scale),
        vec2(slide_w * spec.scale, slide_h * spec.scale),
    );
    let off_t = SlideTransform::from_parts(spec.scale, off_slide_rect, vec2(slide_w, slide_h));

    let mut media_cache = MediaCache::new();
    let img = render_ui_at_bounded(
        buf_w,
        buf_h,
        SAVE_PICTURE_MAX_SIDE,
        1.0,
        None,
        |ctx| {
            if provider.is_some() {
                crate::font::set_system_font_provider(ctx, provider.clone());
            }
            ctx.data_mut(|d| {
                d.insert_temp(
                    egui::Id::unique("coursecraft-clear-color"),
                    egui::Color32::TRANSPARENT,
                );
            });
            crate::text_layout::set_text_language(ctx, course.language.as_deref());
            install_course_fonts(ctx, course, media);
        },
        |ctx| {
            let mut adjusted;
            let paint_items = if slide.question.is_some() {
                adjusted = items.clone();
                crate::adjust_question_prompt_layout(
                    ctx,
                    &mut adjusted,
                    slide,
                    Some(&course.theme),
                    course.slide_size,
                );
                adjusted.as_slice()
            } else {
                items.as_slice()
            };
            let painter = ctx
                .layer_painter(egui::LayerId::background())
                .with_clip_rect(Rect::from_min_size(
                    Pos2::ZERO,
                    vec2(pixel_w as f32, pixel_h as f32),
                ));
            crate::paint::paint_items_with_clip(
                &painter,
                &off_t,
                paint_items,
                Highlight::default(),
                Some((&mut media_cache, media)),
                Some(&course.theme),
                Some(course.slide_background(slide)),
                (0.0, 0.0),
                crate::paint::PaintClip::Painter,
            );
        },
    )?;
    let mut img = crop_rgba_image(img, pixel_w, pixel_h);
    unpremultiply_rgba(&mut img.pixels);
    encode_png(&img)
}

/// Encode an [`RgbaImage`] to PNG bytes.
///
/// Delegates to `coursecraft-media`'s safe PNG encoder.
///
/// # Errors
/// Returns [`RenderError::Media`] if PNG encoding fails.
pub fn encode_png(img: &RgbaImage) -> Result<Vec<u8>, RenderError> {
    coursecraft_media::encode_png_rgba(img.width, img.height, &img.pixels)
        .map_err(RenderError::Media)
}

/// Decode a PNG (or supported raster image) into an [`RgbaImage`].
///
/// Delegates to `coursecraft-media`'s safe image decoder.
///
/// # Errors
/// Returns [`RenderError::Media`] if decoding fails or image dimensions exceed limits.
pub fn decode_png(bytes: &[u8]) -> Result<RgbaImage, RenderError> {
    let img = coursecraft_media::decode_image(bytes, &coursecraft_media::Limits::default())
        .map_err(RenderError::Media)?;
    Ok(RgbaImage {
        width: img.width,
        height: img.height,
        pixels: img.pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape_fill::fill_contours;
    use crate::shape_geometry::{Pt, shape_contours};
    use coursecraft_course::ShapeKind;

    fn point_in_contours(point: Pt, contours: &[Vec<Pt>]) -> bool {
        let mut inside = false;
        for contour in contours {
            let mut in_this = false;
            for (i, &a) in contour.iter().enumerate() {
                let Some(&b) = contour.get((i + 1) % contour.len()) else {
                    continue;
                };
                if (a.1 > point.1) != (b.1 > point.1) {
                    let dy = b.1 - a.1;
                    if dy.abs() <= f32::EPSILON {
                        continue;
                    }
                    let x = a.0 + (point.1 - a.1) / dy * (b.0 - a.0);
                    if point.0 < x {
                        in_this = !in_this;
                    }
                }
            }
            if in_this {
                inside = !inside;
            }
        }
        inside
    }

    fn render_mesh(mesh: &egui::Mesh, width: u32, height: u32) -> Vec<u8> {
        let mut pixels = vec![255u8; (width as usize * height as usize * 4).max(1)];
        let clip = Rect::from_min_max(Pos2::ZERO, egui::pos2(width as f32, height as f32));
        for [a, b, c] in mesh.triangles() {
            let (Some(v0), Some(v1), Some(v2)) = (
                mesh.vertices.get(a as usize),
                mesh.vertices.get(b as usize),
                mesh.vertices.get(c as usize),
            ) else {
                continue;
            };
            rasterise_triangle(v0, v1, v2, clip, None, &mut pixels, width, height);
        }
        pixels
    }

    fn assert_interior_is_exact(kind: ShapeKind, w: f32, h: f32, ppp: f32) {
        let contours = shape_contours(kind, w, h);
        assert!(!contours.is_empty(), "{kind:?} has no contours");
        let fill = egui::Color32::from_rgb(10, 20, 30);
        let mesh = fill_contours(&contours, fill, ppp);
        let width = w as u32;
        let height = h as u32;
        let pixels = render_mesh(&mesh, width, height);
        let expected = [fill.r(), fill.g(), fill.b(), fill.a()];
        let mut sampled = 0usize;
        for y in 2..height.saturating_sub(2) {
            for x in 2..width.saturating_sub(2) {
                let point = (x as f32 + 0.5, y as f32 + 0.5);
                if !point_in_contours(point, &contours) {
                    continue;
                }
                sampled += 1;
                let idx = (y as usize * width as usize + x as usize) * 4;
                let Some(pixel) = pixels.get(idx..idx + 4) else {
                    continue;
                };
                assert_eq!(
                    pixel, expected,
                    "{kind:?} at {w}x{h}: interior pixel ({x}, {y}) is {pixel:?}, not {expected:?}"
                );
            }
        }
        assert!(sampled > 0, "{kind:?} had no interior pixels to sample");
    }

    #[test]
    fn interior_pixels_are_exactly_the_fill_without_fringe_seams() {
        assert_interior_is_exact(ShapeKind::SnipDiagonal, 200.0, 120.0, 0.0);
        assert_interior_is_exact(ShapeKind::SnipDiagonal, 200.0, 120.0, 1.0);
        assert_interior_is_exact(ShapeKind::Star5, 200.0, 120.0, 1.0);
        assert_interior_is_exact(ShapeKind::CrossMark, 200.0, 120.0, 1.0);
        assert_interior_is_exact(ShapeKind::ArrowRight, 200.0, 120.0, 1.0);
        assert_interior_is_exact(ShapeKind::ArrowUp, 120.0, 200.0, 1.0);
    }

    #[test]
    fn m54_i07_forced_layer_compose_substitutes_variables_includes_state_extras_and_clips_scroll_panels()
     {
        struct NoMedia;
        impl MediaSource for NoMedia {
            fn get(&self, _src: &str) -> crate::media::MediaFetch {
                crate::media::MediaFetch::Missing
            }
        }

        let course: Course = serde_json::from_str(
            r##"{
            "schema_version": 1,
            "id": "m54_i07",
            "title": "Forced Layer",
            "slide_size": { "w": 800, "h": 600 },
            "variables": [{
                "name": "LearnerName",
                "value": "Ada"
            }],
            "scenes": [{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 1000,
                    "background": "#FFFFFF",
                    "objects": [],
                    "layers": [{
                        "id": "feedback",
                        "name": "Feedback",
                        "duration_ms": 1000,
                        "objects": [
                            {
                                "id": "greeting",
                                "kind": {
                                    "type": "text",
                                    "text": "Hello %LearnerName%",
                                    "style": { "size": 24, "color": "#111111" }
                                },
                                "frame": { "x": 40, "y": 40, "w": 300, "h": 50 }
                            },
                            {
                                "id": "badge-btn",
                                "initial_state": "visited",
                                "kind": {
                                    "type": "button",
                                    "label": "Done",
                                    "fill": "#2E6F9E"
                                },
                                "frame": { "x": 40, "y": 110, "w": 160, "h": 44 },
                                "states": [{
                                    "name": "visited",
                                    "extras": [{
                                        "id": "badge-1",
                                        "frame": { "x": 140, "y": -6, "w": 20, "h": 20 },
                                        "kind": { "type": "shape", "shape": "ellipse", "fill": "#22C55E" }
                                    }]
                                }]
                            },
                            {
                                "id": "panel-1",
                                "kind": {
                                    "type": "scroll_panel",
                                    "content_height": 400.0
                                },
                                "frame": { "x": 50, "y": 200, "w": 300, "h": 200 }
                            },
                            {
                                "id": "panel-child",
                                "panel": "panel-1",
                                "kind": {
                                    "type": "shape",
                                    "shape": "rectangle",
                                    "fill": "#0000FF"
                                },
                                "frame": { "x": 70, "y": 220, "w": 120, "h": 80 }
                            }
                        ]
                    }]
                }]
            }]
        }"##,
        )
        .expect("valid course");

        let mut player = Player::new(&course).expect("player");
        player.handle(&Input::Start);
        assert!(
            !player
                .state()
                .visible_layers
                .iter()
                .any(|l| l == "feedback"),
            "feedback layer should not be visible at timeline start"
        );

        let items = compose_with_layers(&player, Some(&["feedback".to_owned()]));

        // 1. Variable substitution in text object on forced layer
        let greeting = items
            .iter()
            .find(|i| matches!(&i.hit, crate::compose::Hit::Object(id) if id == "greeting"))
            .expect("greeting item");
        let rendered_text = match &greeting.visual {
            crate::compose::Visual::Text { runs, .. } => {
                runs.iter().map(|r| r.text.as_str()).collect::<String>()
            }
            other => panic!("expected Visual::Text, got {other:?}"),
        };
        assert_eq!(rendered_text, "Hello Ada");

        // 2. StateExtra badge/shape present on forced layer
        assert!(
            items.iter().any(|i| i.is_state_extra),
            "expected StateExtra draw item on forced layer"
        );

        // 3. ScrollPanel child clipped to panel rect
        let child = items
            .iter()
            .find(|i| matches!(&i.hit, crate::compose::Hit::Object(id) if id == "panel-child"))
            .expect("panel-child item");
        assert_eq!(
            child.clip_rect,
            Some(Rect::from_min_size(
                Pos2::new(50.0, 200.0),
                vec2(300.0, 200.0)
            ))
        );

        // 4. Offscreen render in Player mode succeeds and produces non-empty pixels
        let opts = RenderOptions {
            width: 400,
            mode: RenderMode::Player,
            layers: vec!["feedback".to_owned()],
            at_ms: None,
        };
        let img = render_slide_rgba(&course, "s1", &opts, &NoMedia).expect("render forced layer");
        assert_eq!(img.width, 400);
        assert_eq!(img.height, 300);
        assert!(
            img.pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p != &[255, 255, 255, 255]),
            "expected non-background pixels in forced layer render"
        );
    }

    #[test]
    fn m54_i07_forced_layer_keeps_base_objects_when_unrequested_trigger_layer_hides_base() {
        let course: Course = serde_json::from_str(
            r##"{
            "schema_version": 1,
            "id": "m54_i07_base_hidden",
            "title": "Forced Layer Base Visibility",
            "slide_size": { "w": 800, "h": 600 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 1000,
                    "background": "#FFFFFF",
                    "objects": [{
                        "id": "base-box",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                        "frame": { "x": 20, "y": 20, "w": 100, "h": 100 }
                    }],
                    "layers": [
                        {
                            "id": "modal",
                            "name": "Modal",
                            "duration_ms": 1000,
                            "hide_base_objects": true,
                            "objects": [{
                                "id": "modal-box",
                                "kind": { "type": "shape", "shape": "rectangle", "fill": "#00FF00" },
                                "frame": { "x": 150, "y": 20, "w": 100, "h": 100 }
                            }]
                        },
                        {
                            "id": "feedback",
                            "name": "Feedback",
                            "duration_ms": 1000,
                            "hide_base_objects": false,
                            "objects": [{
                                "id": "fb-box",
                                "kind": { "type": "shape", "shape": "rectangle", "fill": "#0000FF" },
                                "frame": { "x": 300, "y": 20, "w": 100, "h": 100 }
                            }]
                        }
                    ],
                    "triggers": [{
                        "action": { "action": "show_layer", "layer": "modal" },
                        "when": { "event": "timeline_starts" }
                    }]
                }]
            }]
        }"##,
        )
        .expect("valid course");

        let mut player = Player::new(&course).expect("player");
        player.handle(&Input::Start);
        assert!(
            player.base_objects_hidden(),
            "trigger-opened modal layer hides base objects in live state"
        );

        let has_obj = |items: &[crate::compose::DrawItem], id: &str| {
            items
                .iter()
                .any(|i| matches!(&i.hit, crate::compose::Hit::Object(oid) if oid == id))
        };

        // Forcing `feedback` (hide_base_objects: false) must still draw base objects
        // even though the unrequested `modal` layer has hide_base_objects: true.
        let fb_items = compose_with_layers(&player, Some(&["feedback".to_owned()]));
        assert!(has_obj(&fb_items, "base-box"), "base-box should be drawn");
        assert!(has_obj(&fb_items, "fb-box"), "fb-box should be drawn");
        assert!(
            !has_obj(&fb_items, "modal-box"),
            "unrequested modal-box must not be drawn"
        );

        // Forcing `modal` (hide_base_objects: true) hides base objects.
        let modal_items = compose_with_layers(&player, Some(&["modal".to_owned()]));
        assert!(
            !has_obj(&modal_items, "base-box"),
            "base-box should be hidden by forced modal layer"
        );
        assert!(
            has_obj(&modal_items, "modal-box"),
            "modal-box should be drawn"
        );
        assert!(!has_obj(&modal_items, "fb-box"), "fb-box must not be drawn");
    }

    #[test]
    fn m90_t1_persistent_renderer_matches_fresh_render_byte_for_byte() {
        use coursecraft_playback::VideoFrame;
        use std::sync::{Arc, Mutex};

        struct MockVideoMedia {
            frame: Mutex<Option<Arc<VideoFrame>>>,
        }

        impl MediaSource for MockVideoMedia {
            fn get(&self, _src: &str) -> crate::media::MediaFetch {
                crate::media::MediaFetch::Missing
            }

            fn video_frame(&self, object: &str) -> Option<Arc<VideoFrame>> {
                if object == "vid1" {
                    self.frame.lock().expect("lock").clone()
                } else {
                    None
                }
            }
        }

        let course = Course::from_json(
            r##"{
            "schema_version": 1,
            "id": "m90-persistent-test",
            "title": "Persistent Renderer Test",
            "scenes": [{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [
                    {
                        "id": "s1",
                        "title": "Static & Animated",
                        "duration_ms": 2000,
                        "objects": [
                            {
                                "id": "txt1",
                                "name": "Title",
                                "kind": {"type": "text", "text": "Hello CourseCraft"},
                                "frame": {"x": 80, "y": 60, "w": 600, "h": 80}
                            },
                            {
                                "id": "shp1",
                                "name": "Animated Box",
                                "kind": {"type": "shape", "shape": "rectangle", "fill": "#2563EB"},
                                "frame": {"x": 80, "y": 180, "w": 300, "h": 180},
                                "entrance": {"effect": {"type": "fade"}, "duration_ms": 500}
                            }
                        ]
                    },
                    {
                        "id": "s2",
                        "title": "Video Slide",
                        "duration_ms": 2000,
                        "objects": [
                            {
                                "id": "vid1",
                                "name": "Video",
                                "kind": {"type": "video", "src": "clip.mp4", "autoplay": true},
                                "frame": {"x": 80, "y": 80, "w": 320, "h": 180}
                            }
                        ]
                    }
                ]
            }]
        }"##,
        )
        .expect("valid course");

        let make_video_frame = |pts_ms: u64, r: u8, g: u8, b: u8| {
            let w = 16u32;
            let h = 12u32;
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for _ in 0..(w * h) {
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
            Arc::new(VideoFrame {
                pts_ms,
                width: w,
                height: h,
                rgba,
            })
        };

        let media = MockVideoMedia {
            frame: Mutex::new(None),
        };
        let mut player = Player::new(&course).expect("player");
        player.handle(&Input::Start);

        let mut renderer = OffscreenRenderer::new();
        let width = 320;

        // 1. Slide 1 during entrance animation (t = 0.0, 0.25, 0.6).
        for (tick_ms, time_s) in [(0u32, 0.0f64), (250, 0.25), (350, 0.6)] {
            if tick_ms > 0 {
                player.handle(&Input::Tick { ms: tick_ms });
            }
            let persistent = renderer
                .render_player(&player, width, &[], &media, Some(time_s))
                .expect("persistent render");
            let fresh = render_player_rgba(&player, width, &[], &media, Some(time_s))
                .expect("fresh render");
            assert_eq!(persistent.width, fresh.width);
            assert_eq!(persistent.height, fresh.height);
            assert_eq!(persistent.pixels, fresh.pixels);
        }

        // 2. Unchanged second frame on slide 1 hits the cache and matches byte-for-byte.
        let cached_ptr = {
            let first = renderer
                .render_player(&player, width, &[], &media, Some(0.6))
                .expect("cached render");
            first.pixels.as_ptr()
        };
        let second = renderer
            .render_player(&player, width, &[], &media, Some(0.6))
            .expect("second cached render");
        assert_eq!(
            second.pixels.as_ptr(),
            cached_ptr,
            "unchanged frame should reuse cached RgbaImage"
        );
        let fresh_static =
            render_player_rgba(&player, width, &[], &media, Some(0.6)).expect("fresh static");
        assert_eq!(second.pixels, fresh_static.pixels);

        // 3. Jump to video slide and change the video frame across calls.
        player.handle(&Input::Next);
        *media.frame.lock().expect("lock") = Some(make_video_frame(0, 220, 40, 40));
        let v1_persistent = renderer
            .render_player(&player, width, &[], &media, Some(1.0))
            .expect("v1")
            .clone();
        let v1_fresh =
            render_player_rgba(&player, width, &[], &media, Some(1.0)).expect("v1 fresh");
        assert_eq!(v1_persistent.pixels, v1_fresh.pixels);

        *media.frame.lock().expect("lock") = Some(make_video_frame(100, 40, 200, 80));
        let v2_persistent = renderer
            .render_player(&player, width, &[], &media, Some(1.1))
            .expect("v2")
            .clone();
        let v2_fresh =
            render_player_rgba(&player, width, &[], &media, Some(1.1)).expect("v2 fresh");
        assert_eq!(v2_persistent.pixels, v2_fresh.pixels);
        assert_ne!(
            v1_persistent.pixels, v2_persistent.pixels,
            "changing video frame must invalidate frame cache"
        );
    }

    #[test]
    fn m104_s1_language_invalidates_frame() {
        let mut course =
            Course::from_json(include_str!("../../../examples/hello-course/course.json")).unwrap();
        let mut renderer = OffscreenRenderer::new();
        for tag in ["en", "he-IL"] {
            course.language = Some(tag.into());
            let mut player = Player::new(&course).unwrap();
            player.handle(&Input::Start);
            let rendered = renderer
                .render_player(&player, 320, &[], &TestNoMedia, None)
                .unwrap()
                .clone();
            assert_eq!(
                crate::text_layout::text_language(&renderer.ctx).as_deref(),
                Some(tag.trim())
            );
            let mut fresh = OffscreenRenderer::new();
            let expected = fresh
                .render_player(&player, 320, &[], &TestNoMedia, None)
                .unwrap();
            assert_eq!(rendered.pixels, expected.pixels);
        }
    }

    #[test]
    fn m90_t1_persistent_renderer_settles_lazy_system_font_after_warmup() {
        use std::sync::Arc;

        struct MockSystemFont;

        impl crate::font::SystemFontProvider for MockSystemFont {
            fn load_face(
                &self,
                family: &str,
                style: coursecraft_course::FontStyle,
            ) -> Option<(coursecraft_course::FontStyle, crate::font::SystemFontData)> {
                if family.eq_ignore_ascii_case("MockHeavy") {
                    Some((
                        style,
                        crate::font::SystemFontData {
                            bytes: Arc::from(coursecraft_media::text_metrics::INTER_BOLD),
                            face_index: 0,
                        },
                    ))
                } else {
                    None
                }
            }
        }

        struct EmptyMedia;
        impl MediaSource for EmptyMedia {
            fn get(&self, _src: &str) -> crate::media::MediaFetch {
                crate::media::MediaFetch::Missing
            }
        }

        let course = Course::from_json(
            r##"{
            "schema_version": 1,
            "id": "m90-lazy-font-test",
            "title": "Lazy System Font Test",
            "slide_size": { "w": 640, "h": 360 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [
                    {
                        "id": "s1",
                        "title": "Warmup",
                        "duration_ms": 1000,
                        "objects": [{
                            "id": "t1",
                            "kind": { "type": "text", "text": "Hello", "runs": [{ "text": "Hello", "size": 48, "color": "#000000" }] },
                            "frame": { "x": 40, "y": 40, "w": 400, "h": 80 }
                        }]
                    },
                    {
                        "id": "s2",
                        "title": "Lazy Font",
                        "duration_ms": 1000,
                        "objects": [
                            {
                                "id": "t2a",
                                "kind": { "type": "text", "text": "Hello", "runs": [{ "text": "Hello", "size": 48, "color": "#000000" }] },
                                "frame": { "x": 40, "y": 40, "w": 400, "h": 80 }
                            },
                            {
                                "id": "t2b",
                                "kind": { "type": "text", "text": "Hello", "runs": [{ "text": "Hello", "size": 48, "font": "MockHeavy", "color": "#000000" }] },
                                "frame": { "x": 40, "y": 140, "w": 400, "h": 80 }
                            }
                        ]
                    },
                    {
                        "id": "s3",
                        "title": "Regular Control",
                        "duration_ms": 1000,
                        "objects": [
                            {
                                "id": "t3a",
                                "kind": { "type": "text", "text": "Hello", "runs": [{ "text": "Hello", "size": 48, "color": "#000000" }] },
                                "frame": { "x": 40, "y": 40, "w": 400, "h": 80 }
                            },
                            {
                                "id": "t3b",
                                "kind": { "type": "text", "text": "Hello", "runs": [{ "text": "Hello", "size": 48, "font": "Inter", "color": "#000000" }] },
                                "frame": { "x": 40, "y": 140, "w": 400, "h": 80 }
                            }
                        ]
                    }
                ]
            }]
        }"##,
        )
        .expect("valid course");

        let provider: Arc<dyn crate::font::SystemFontProvider> = Arc::new(MockSystemFont);
        let mut renderer = OffscreenRenderer::new();
        crate::font::set_system_font_provider(&renderer.ctx, Some(Arc::clone(&provider)));

        let mut player = Player::new(&course).expect("player");
        player.handle(&Input::Start);

        // Warm up on slide 1 so `renderer.warmed` is true and Inter Regular glyphs are cached.
        renderer
            .render_player(&player, 320, &[], &EmptyMedia, None)
            .expect("warmup slide 1");
        assert!(renderer.warmed, "renderer should be warmed after slide 1");

        // Advance to slide 2 where default text touches ctx.fonts() before MockHeavy installs.
        player.handle(&Input::Next);
        let after_warmup = renderer
            .render_player(&player, 320, &[], &EmptyMedia, None)
            .expect("slide 2 after warmup")
            .clone();

        // Force an uncached re-render now that MockHeavy is definitely applied.
        renderer.last_key = None;
        renderer.last_image = None;
        let settled = renderer
            .render_player(&player, 320, &[], &EmptyMedia, None)
            .expect("slide 2 settled")
            .clone();

        // Also compare with a fresh OffscreenRenderer carrying the same provider.
        let mut fresh_renderer = OffscreenRenderer::new();
        crate::font::set_system_font_provider(&fresh_renderer.ctx, Some(provider));
        let fresh = fresh_renderer
            .render_player(&player, 320, &[], &EmptyMedia, None)
            .expect("slide 2 fresh")
            .clone();

        assert_eq!(
            after_warmup.pixels, settled.pixels,
            "lazy system font must settle before caching slide 2"
        );
        assert_eq!(
            after_warmup.pixels, fresh.pixels,
            "warmed renderer must match a fresh renderer with the same system font"
        );

        // Confirm MockHeavy actually rendered Inter Bold rather than falling back to Inter Regular.
        player.handle(&Input::Next);
        let regular_control = renderer
            .render_player(&player, 320, &[], &EmptyMedia, None)
            .expect("slide 3 regular")
            .clone();
        assert_ne!(
            after_warmup.pixels, regular_control.pixels,
            "MockHeavy (Inter Bold) must visibly differ from Inter Regular"
        );
    }

    #[test]
    fn m90_t1_persistent_renderer_invalidates_replaced_video_frame_in_fading_group() {
        use coursecraft_playback::VideoFrame;
        use std::sync::{Arc, Mutex};

        struct MockVideoMedia {
            frame: Mutex<Option<Arc<VideoFrame>>>,
        }

        impl MediaSource for MockVideoMedia {
            fn get(&self, _src: &str) -> crate::media::MediaFetch {
                crate::media::MediaFetch::Missing
            }

            fn video_frame(&self, object: &str) -> Option<Arc<VideoFrame>> {
                if object == "vid1" {
                    self.frame.lock().expect("lock").clone()
                } else {
                    None
                }
            }
        }

        let make_frame = |pts_ms: u64, r: u8, g: u8, b: u8| {
            let w = 16u32;
            let h = 12u32;
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for _ in 0..(w * h) {
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
            Arc::new(VideoFrame {
                pts_ms,
                width: w,
                height: h,
                rgba,
            })
        };

        // Direct ABA guard check: dropping the first Arc while VideoFrameRef holds Weak
        // keeps the old control block reserved so a fresh allocation with identical
        // pts_ms and dimensions never compares equal.
        let first_arc = make_frame(0, 220, 40, 40);
        let first_ref = VideoFrameRef {
            frame: Arc::downgrade(&first_arc),
            pts_ms: first_arc.pts_ms,
            width: first_arc.width,
            height: first_arc.height,
        };
        drop(first_arc);
        let second_arc = make_frame(0, 40, 200, 80);
        let second_ref = VideoFrameRef {
            frame: Arc::downgrade(&second_arc),
            pts_ms: second_arc.pts_ms,
            width: second_arc.width,
            height: second_arc.height,
        };
        assert!(
            first_ref != second_ref,
            "Weak guard must prevent ABA even when old Arc drops before new allocation"
        );
        drop(second_arc);

        let course = Course::from_json(
            r##"{
            "schema_version": 1,
            "id": "m90-fading-video-test",
            "title": "Fading Group Video Test",
            "slide_size": { "w": 640, "h": 360 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "Fading Video Group",
                    "duration_ms": 2000,
                    "groups": [{
                        "id": "g1",
                        "entrance": { "effect": { "type": "fade" }, "duration_ms": 1000, "easing": "linear" }
                    }],
                    "objects": [
                        {
                            "id": "vid1",
                            "group": "g1",
                            "kind": { "type": "video", "src": "clip.mp4", "autoplay": true },
                            "frame": { "x": 40, "y": 40, "w": 240, "h": 140 }
                        },
                        {
                            "id": "box1",
                            "group": "g1",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#222222" },
                            "frame": { "x": 320, "y": 40, "w": 120, "h": 120 }
                        }
                    ]
                }]
            }]
        }"##,
        )
        .expect("valid course");

        let media = MockVideoMedia {
            frame: Mutex::new(Some(make_frame(0, 220, 40, 40))),
        };
        let mut player = Player::new(&course).expect("player");
        player.handle(&Input::Start);
        player.handle(&Input::Tick { ms: 500 });

        let mut renderer = OffscreenRenderer::new();
        let v1_persistent = renderer
            .render_player(&player, 320, &[], &media, Some(0.5))
            .expect("v1")
            .clone();
        let v1_fresh = render_player_rgba(&player, 320, &[], &media, Some(0.5)).expect("v1 fresh");
        assert_eq!(v1_persistent.pixels, v1_fresh.pixels);

        // Drop the old Arc<VideoFrame> before allocating the replacement frame.
        *media.frame.lock().expect("lock") = None;
        *media.frame.lock().expect("lock") = Some(make_frame(100, 40, 200, 80));

        let v2_persistent = renderer
            .render_player(&player, 320, &[], &media, Some(0.5))
            .expect("v2")
            .clone();
        let v2_fresh = render_player_rgba(&player, 320, &[], &media, Some(0.5)).expect("v2 fresh");
        assert_eq!(v2_persistent.pixels, v2_fresh.pixels);
        assert_ne!(
            v1_persistent.pixels, v2_persistent.pixels,
            "replacing video frame in a fading group must invalidate cache"
        );
    }

    #[test]
    fn m90_t1_persistent_renderer_rerasterises_resized_svg_without_debounce() {
        use std::sync::Arc;

        const SVG_BYTES: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><rect width="100" height="100" fill="#FFFFFF"/><polygon points="50,5 95,95 5,95" fill="#1D4ED8"/><circle cx="50" cy="60" r="18" fill="#F59E0B"/></svg>"##;

        struct SvgMedia;
        impl MediaSource for SvgMedia {
            fn get(&self, src: &str) -> crate::media::MediaFetch {
                if src == "icon.svg" {
                    crate::media::MediaFetch::Ready(Arc::from(SVG_BYTES))
                } else {
                    crate::media::MediaFetch::Missing
                }
            }
        }

        let course = Course::from_json(
            r##"{
            "schema_version": 1,
            "id": "m90-svg-resize-test",
            "title": "SVG Resize Test",
            "slide_size": { "w": 640, "h": 360 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [
                    {
                        "id": "s1",
                        "title": "Small SVG",
                        "duration_ms": 1000,
                        "objects": [{
                            "id": "img1",
                            "kind": { "type": "image", "src": "icon.svg", "alt": "Small icon" },
                            "frame": { "x": 20, "y": 20, "w": 40, "h": 40 }
                        }]
                    },
                    {
                        "id": "s2",
                        "title": "Large SVG",
                        "duration_ms": 1000,
                        "objects": [{
                            "id": "img2",
                            "kind": { "type": "image", "src": "icon.svg", "alt": "Large icon" },
                            "frame": { "x": 40, "y": 20, "w": 320, "h": 320 }
                        }]
                    }
                ]
            }]
        }"##,
        )
        .expect("valid course");

        for (t1, t2) in [(None, None), (Some(0.0), Some(0.04))] {
            let mut player = Player::new(&course).expect("player");
            player.handle(&Input::Start);

            let mut renderer = OffscreenRenderer::new();
            renderer
                .render_player(&player, 640, &[], &SvgMedia, t1)
                .expect("slide 1 small svg");

            player.handle(&Input::Next);
            let persistent = renderer
                .render_player(&player, 640, &[], &SvgMedia, t2)
                .expect("slide 2 large svg");
            let fresh =
                render_player_rgba(&player, 640, &[], &SvgMedia, t2).expect("fresh slide 2");

            assert_eq!(persistent.width, fresh.width);
            assert_eq!(persistent.height, fresh.height);
            assert_eq!(
                persistent.pixels, fresh.pixels,
                "resized SVG (t1={t1:?}, t2={t2:?}) must re-rasterise cleanly without debounce"
            );
        }
    }

    struct TestNoMedia;
    impl MediaSource for TestNoMedia {
        fn get(&self, _src: &str) -> crate::media::MediaFetch {
            crate::media::MediaFetch::Missing
        }
    }

    #[test]
    fn m100_s13a_save_object_png_transparent_and_cropped_with_shadow_glow_rotation() {
        let course = Course::from_json(
            r##"{
            "schema_version": 1,
            "id": "c1",
            "title": "Save Pic",
            "slide_size": { "w": 640, "h": 360 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "sl1",
                    "title": "Slide",
                    "duration_ms": 1000,
                    "objects": [{
                        "id": "s1",
                        "name": "Card",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#E03030" },
                        "frame": { "x": 4.0, "y": 4.0, "w": 80.0, "h": 60.0 },
                        "rotation": 25.0,
                        "shadow": { "color": "#00000080", "offset_x": 10.0, "offset_y": 12.0, "blur": 8.0 },
                        "glow": { "color": "#3080FF80", "size": 10.0 }
                    }]
                }]
            }]
        }"##,
        )
        .expect("course");

        let slide_ref = &course.scenes[0].slides[0];
        let png1 = render_objects_picture_png(
            &course,
            slide_ref,
            None,
            &["s1".to_string()],
            None,
            &TestNoMedia,
            1.0,
        )
        .expect("1x png");
        let png2 = render_objects_picture_png(
            &course,
            slide_ref,
            None,
            &["s1".to_string()],
            None,
            &TestNoMedia,
            2.0,
        )
        .expect("2x png");

        let img1 = decode_png(&png1).expect("decode 1x");
        let img2 = decode_png(&png2).expect("decode 2x");

        // Transparent corners
        assert_eq!(img1.pixels[3], 0, "top-left corner must be transparent");
        let tr = ((img1.width as usize - 1) * 4) + 3;
        assert_eq!(img1.pixels[tr], 0, "top-right corner must be transparent");

        // 2x dimensions roughly double 1x (output safety margin is constant in output px)
        assert!(
            (img2.width as i32 - (img1.width as i32 * 2)).abs() <= 8,
            "2x width {} vs 1x {}",
            img2.width,
            img1.width
        );
        assert!(
            (img2.height as i32 - (img1.height as i32 * 2)).abs() <= 8,
            "2x height {} vs 1x {}",
            img2.height,
            img1.height
        );

        // Straight-alpha edge check on a rotated shape without shadow/glow:
        // semi-transparent red edge pixels over TRANSPARENT must retain bright red (>= 170)
        // rather than dark premultiplied RGB.
        let mut plain_course = course.clone();
        let plain_obj = &mut plain_course.scenes[0].slides[0].objects[0];
        plain_obj.shadow = None;
        plain_obj.glow = None;
        let plain_png = render_objects_picture_png(
            &plain_course,
            &plain_course.scenes[0].slides[0],
            None,
            &["s1".to_string()],
            None,
            &TestNoMedia,
            2.0,
        )
        .expect("plain 2x png");
        let plain_img = decode_png(&plain_png).expect("decode plain 2x");
        let mut saw_semi_red = false;
        for px in plain_img.pixels.as_chunks::<4>().0 {
            let (r, g, b, a) = (px[0], px[1], px[2], px[3]);
            if a > 20 && a < 220 && r > g.saturating_add(80) && r > b.saturating_add(80) {
                assert!(
                    r >= 170,
                    "straight-alpha red edge should not be darkened by premultiplication: rgba=({r},{g},{b},{a})"
                );
                saw_semi_red = true;
            }
        }
        assert!(
            saw_semi_red,
            "expected anti-aliased straight-alpha red edge pixels"
        );

        // Shadow pixels must appear (not clipped at x=0 or y=0).
        let has_shadow = img1
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[3] > 0 && px[0] < 40 && px[1] < 40 && px[2] < 40);
        assert!(has_shadow, "expected shadow pixels in saved PNG");
    }

    #[test]
    fn m100_s13a_save_slide_png_keeps_background_and_clips_to_slide() {
        let mut course = Course::from_json(
            r##"{
            "schema_version": 1,
            "id": "c1",
            "title": "Slide Pic",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "sl1",
                    "title": "Slide",
                    "duration_ms": 1000,
                    "background": "#11AA55",
                    "objects": [{
                        "id": "overhang",
                        "name": "Overhang",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                        "frame": { "x": -50.0, "y": 20.0, "w": 100.0, "h": 100.0 }
                    }]
                }]
            }]
        }"##,
        )
        .expect("course");

        let slide = &course.scenes[0].slides[0];
        let png1 =
            render_slide_picture_png(&course, slide, &TestNoMedia, 1.0).expect("1x slide png");
        let img1 = decode_png(&png1).expect("decode 1x slide");
        assert_eq!((img1.width, img1.height), (1280, 720));

        // Background pixel at bottom-right must match #11AA55
        let idx = ((700 * 1280 + 1200) * 4) as usize;
        assert_eq!(img1.pixels[idx], 0x11);
        assert_eq!(img1.pixels[idx + 1], 0xAA);
        assert_eq!(img1.pixels[idx + 2], 0x55);
        assert_eq!(img1.pixels[idx + 3], 0xFF);

        // 4x works for 1280x720 (5120x2880) and 1920x1080 (7680x4320)
        let png4_hd = render_slide_picture_png(&course, slide, &TestNoMedia, 4.0)
            .expect("4x 1280x720 slide png");
        let img4_hd = decode_png(&png4_hd).expect("decode 4x hd");
        assert_eq!((img4_hd.width, img4_hd.height), (5120, 2880));

        course.slide_size = coursecraft_course::Size { w: 1920, h: 1080 };
        let slide_fhd = &course.scenes[0].slides[0];
        let png4_fhd = render_slide_picture_png(&course, slide_fhd, &TestNoMedia, 4.0)
            .expect("4x 1920x1080 slide png");
        let img4_fhd = coursecraft_media::decode_image(
            &png4_fhd,
            &coursecraft_media::Limits {
                max_width: SAVE_PICTURE_MAX_SIDE,
                max_height: SAVE_PICTURE_MAX_SIDE,
                max_decoded_bytes: SAVE_PICTURE_MAX_PIXELS * 4,
            },
        )
        .expect("decode 4x fhd");
        assert_eq!((img4_fhd.width, img4_fhd.height), (7680, 4320));
    }

    #[test]
    fn m100_s13a_slide_picture_is_clipped_to_the_slide() {
        let course = Course::from_json(
            r##"{
            "schema_version": 1,
            "id": "c1",
            "title": "Off-slide Clip",
            "slide_size": { "w": 640, "h": 360 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "sl1",
                    "title": "Slide",
                    "duration_ms": 1000,
                    "background": "#FFFFFF",
                    "objects": [{
                        "id": "off",
                        "name": "Off Slide",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                        "frame": { "x": -200.0, "y": 40.0, "w": 150.0, "h": 100.0 }
                    }]
                }]
            }]
        }"##,
        )
        .expect("course");
        let slide = &course.scenes[0].slides[0];
        let png =
            render_slide_picture_png(&course, slide, &TestNoMedia, 2.0).expect("2x slide png");
        let img = decode_png(&png).expect("decode");
        assert_eq!((img.width, img.height), (1280, 720));
        assert!(
            img.pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|px| px[0] == 255 && px[1] == 255 && px[2] == 255 && px[3] == 255),
            "off-slide red object must not appear in saved slide picture"
        );
    }

    #[test]
    fn m100_s13a_save_picture_group_video_poster_web_placeholder_and_pixel_cap() {
        let mut course = Course::from_json(
            r##"{
            "schema_version": 1,
            "id": "c1",
            "title": "Multi & Cap",
            "slide_size": { "w": 640, "h": 360 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "sl1",
                    "title": "Slide",
                    "duration_ms": 1000,
                    "objects": [
                        {
                            "id": "tiny",
                            "name": "Tiny",
                            "group": "g1",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#224488" },
                            "frame": { "x": 20.0, "y": 20.0, "w": 4.0, "h": 4.0 }
                        },
                        {
                            "id": "web1",
                            "name": "Web",
                            "group": "g1",
                            "kind": { "type": "web", "source": { "type": "url", "url": "https://example.com" } },
                            "frame": { "x": 100.0, "y": 20.0, "w": 120.0, "h": 80.0 }
                        },
                        {
                            "id": "vid1",
                            "name": "Video",
                            "kind": { "type": "video", "src": "media/clip.mp4" },
                            "frame": { "x": 250.0, "y": 20.0, "w": 120.0, "h": 80.0 }
                        }
                    ],
                    "groups": [{
                        "id": "g1",
                        "name": "Group 1"
                    }]
                }]
            }]
        }"##,
        )
        .expect("course");

        let slide_ref = &course.scenes[0].slides[0];
        // Tiny < 16 px object renders cleanly without panic
        let tiny_png = render_objects_picture_png(
            &course,
            slide_ref,
            None,
            &["tiny".to_string()],
            None,
            &TestNoMedia,
            1.0,
        )
        .expect("tiny png");
        let tiny_img = decode_png(&tiny_png).expect("decode tiny");
        assert!(tiny_img.width < 16 && tiny_img.height < 16);

        // Group render captures web placeholder + tiny shape
        let group_png = render_objects_picture_png(
            &course,
            slide_ref,
            None,
            &["g1".to_string()],
            None,
            &TestNoMedia,
            1.0,
        )
        .expect("group png");
        let group_img = decode_png(&group_png).expect("decode group");
        assert!(group_img.width >= 200);

        // Video placeholder render
        let vid_png = render_objects_picture_png(
            &course,
            slide_ref,
            None,
            &["vid1".to_string()],
            None,
            &TestNoMedia,
            1.0,
        )
        .expect("video placeholder png");
        assert!(!vid_png.is_empty());

        // Hostile scales rejected
        for bad_scale in [f32::NAN, f32::INFINITY, 0.0, -1.0, 99.0] {
            let err = render_slide_picture_png(&course, slide_ref, &TestNoMedia, bad_scale)
                .expect_err("hostile scale must fail");
            assert!(matches!(err, RenderError::InvalidDimensions(_)));
        }

        // Hard pixel cap rejected with clear message
        course.slide_size = coursecraft_course::Size { w: 4000, h: 3000 };
        let slide_huge = &course.scenes[0].slides[0];
        let cap_err = render_slide_picture_png(&course, slide_huge, &TestNoMedia, 4.0)
            .expect_err("exceeding cap must fail");
        let msg = cap_err.to_string();
        assert!(msg.contains("cap") && msg.contains("1×"), "got: {msg}");
    }

    #[test]
    fn m108_b10_wrapped_ltr_continuation_starting_with_rtl_keeps_ltr_order() {
        let mut providers: Vec<Option<std::sync::Arc<dyn crate::font::SystemFontProvider>>> =
            vec![None];
        #[cfg(not(target_arch = "wasm32"))]
        providers.push(Some(std::sync::Arc::new(
            crate::font::IndexFontProvider::desktop().clone(),
        )));

        for provider in providers {
            let mut raster = TextLineRasterizer::new(None, None, provider);
            let prefix = "English lead-in words";
            let continuation = "بالعالم and English........";
            let paragraph = format!("{prefix} {continuation}");

            let prefix_w = raster.measure(prefix, 16.0, false, false);
            let cont_w = raster.measure(continuation, 16.0, false, false);
            let max_width = prefix_w.max(cont_w) + 4.0;
            let lines = raster.wrap(&paragraph, 16.0, false, max_width);
            assert_eq!(lines.len(), 2, "expected 2 wrapped lines: {lines:?}");
            assert!(
                !lines[0].rtl && !lines[1].rtl,
                "continuation line must inherit LTR paragraph direction"
            );
            assert_eq!(lines[1].text, continuation);

            let ltr_pic = raster
                .render_line(&lines[1])
                .expect("LTR continuation line renders");
            let mut rtl_line = lines[1].clone();
            rtl_line.rtl = true;
            let rtl_pic = raster
                .render_line(&rtl_line)
                .expect("RTL reference line renders");
            assert_ne!(
                ltr_pic.gray, rtl_pic.gray,
                "LTR continuation line starting with an RTL word must not flip to RTL order"
            );

            // Trailing periods have ink only near the baseline (bottom half),
            // whereas the RTL word (or its fallback boxes) has ink in the top half.
            // In LTR order the top-half ink is on the left and the trailing dots
            // occupy the right edge; in RTL order the dots flip to the left edge.
            let top_half_ink = |pic: &TextLinePicture, x_range: std::ops::Range<usize>| -> usize {
                let w = pic.width_px as usize;
                let top_h = (pic.height_px as usize) / 2;
                let mut dark = 0usize;
                for y in 0..top_h {
                    for x in x_range.clone() {
                        if pic.gray[y * w + x] < 200 {
                            dark += 1;
                        }
                    }
                }
                dark
            };

            let dots_px = ((raster.measure("........", 16.0, false, false) * TEXT_LINE_SCALE) * 0.7)
                .round() as usize;
            let strip = dots_px.max(4).min((ltr_pic.width_px as usize) / 4);
            let ltr_w = ltr_pic.width_px as usize;
            assert!(
                top_half_ink(&ltr_pic, 0..strip) > 0,
                "LTR continuation must place the RTL word's tall glyphs on the left"
            );
            assert_eq!(
                top_half_ink(&ltr_pic, (ltr_w - strip)..ltr_w),
                0,
                "LTR continuation must keep the trailing dots on the right"
            );

            let rtl_w = rtl_pic.width_px as usize;
            assert_eq!(
                top_half_ink(&rtl_pic, 0..strip),
                0,
                "RTL control must flip the trailing dots to the left"
            );
            assert!(
                top_half_ink(&rtl_pic, (rtl_w - strip)..rtl_w) > 0,
                "RTL control must place the RTL word on the right"
            );
        }
    }

    /// Ink pixels (darker than the page) in a rasterised line picture.
    fn ink_pixels(pic: &TextLinePicture) -> usize {
        pic.gray.iter().filter(|&&g| g < 248).count()
    }

    #[test]
    fn m108_b12_missing_scripts_draw_boxes_without_a_font_provider() {
        // No installed-font provider (as on a machine with no font for the
        // script, and in the web player): characters no bundled font covers
        // draw the visible missing-glyph box instead of nothing.
        let mut raster = TextLineRasterizer::new(None, None, None);
        for (text, bold) in [
            ("नमस्ते दुनिया", false),
            ("नमस्ते दुनिया", true),
            ("Привет мир", false),
            ("Привет мир", true),
            ("مرحبا بالعالم", false),
            ("مرحبا بالعالم", true),
            ("\u{25FB}", false),
            ("\u{25FB}", true),
        ] {
            let lines = raster.wrap(text, 16.0, bold, 1000.0);
            assert_eq!(lines.len(), 1, "{text:?}");
            assert!(lines[0].width_pt > 0.0, "{text:?} measures no width");
            let pic = raster
                .render_line(&lines[0])
                .unwrap_or_else(|| panic!("{text:?} (bold={bold}) rasterises to nothing"));
            assert!(ink_pixels(&pic) > 0, "{text:?} (bold={bold}) draws no ink");
            assert!(pic.width_pt > 0.0 && pic.height_pt > 0.0, "{text:?}");
        }
    }

    #[test]
    fn m108_b12_joiners_marks_and_bidi_controls_stay_invisible() {
        // Characters that are meant to be invisible keep zero width next to
        // a drawn letter; only genuinely missing visible text gets a box.
        let mut raster = TextLineRasterizer::new(None, None, None);
        let plain = raster.measure("ab", 16.0, false, false);
        for text in [
            "a\u{200D}b", // zero width joiner
            "a\u{200C}b", // zero width non-joiner
            "a\u{FE0F}b", // variation selector
            "a\u{200F}b", // right-to-left mark
            "a\u{202E}b", // right-to-left override
            "a\u{2066}b", // left-to-right isolate
            "e\u{0301}",  // combining acute on a drawn base
            "ab\u{0301}", // combining acute after a drawn letter
        ] {
            let w = raster.measure(text, 16.0, false, false);
            let base = if text.starts_with('e') { "e" } else { "ab" };
            let base_w = if base == "ab" {
                plain
            } else {
                raster.measure("e", 16.0, false, false)
            };
            assert!(
                (w - base_w).abs() < 0.5,
                "{text:?} changes width {w} vs {base_w}"
            );
        }
        // A combining mark on a missing base still draws (one box for the
        // cluster), it does not vanish with the base.
        let lines = raster.wrap("क\u{094D}क", 16.0, false, 1000.0);
        let pic = raster.render_line(&lines[0]).expect("conjunct renders");
        assert!(ink_pixels(&pic) > 0);
    }

    #[test]
    fn m108_b12_drawn_text_keeps_its_width_with_the_visible_notdef() {
        // Text that drew before keeps its exact measured widths: the patch
        // only gives the empty `.notdef` an outline, at the same advance.
        let mut raster = TextLineRasterizer::new(None, None, None);
        for text in ["Hello world", "Sphinx of black quartz", "0123456789"] {
            for bold in [false, true] {
                let w = raster.measure(text, 20.0, bold, false);
                assert!(w > 0.0, "{text:?}");
                let lines = raster.wrap(text, 20.0, bold, 2000.0);
                assert_eq!(lines.len(), 1);
                assert!((lines[0].width_pt - w).abs() < 0.01, "{text:?} bold={bold}");
            }
        }
        // A missing character advances by the primary face's `.notdef`
        // advance, the same space it silently took before.
        let unit = raster.measure("\u{25FB}", 20.0, false, false);
        let two = raster.measure("\u{25FB}\u{25FB}", 20.0, false, false);
        assert!((two - 2.0 * unit).abs() < 0.5, "{unit} vs {two}");
    }
}
