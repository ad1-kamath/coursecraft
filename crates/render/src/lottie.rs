//! Lottie parsing and painting (L3).
//!
//! Parsing is deliberately suspicious of its input: the file size, JSON depth,
//! element count, composition size, frame rate and frame count are all capped
//! before anything reaches `velato`, and a rejected file becomes a placeholder
//! with a message. Painting goes through an [`velato::RenderSink`] that emits
//! epaint meshes, so the canvas, preview, player, offscreen renderer and wasm
//! player all draw the same thing.
//!
//! Known limits: velato does not expose the Lottie fill rule, so fills use the
//! shape code's even-odd triangulator (non-zero is emulated by dropping nested
//! contours that wind the same way). Strokes reuse the existing band builder,
//! so joins are miter/bevel and caps are its fixed square ends; Lottie dash
//! patterns are approximated as dash or dot.
//!
//! Layer masks clip to exact flattened mask paths (`Add`, `Subtract`, `Intersect`,
//! `None`, `inverted`, mask `opacity`, and animated mask paths), and track mattes
//! (`Alpha` / `InvertedAlpha`, exposed by `velato 0.12` as `Compose::SrcIn` /
//! `Compose::SrcOut`) isolate and mask the target layer without drawing the
//! matte layer. Embedded `data:` URI raster images (`png`, `jpeg`, `webp`, `gif`)
//! are decoded once per composition load under `coursecraft-media` limits;
//! external image paths and URLs are refused and logged once as a warning.
//! Remaining `velato 0.12` limits: Luma vs Alpha track-matte distinction
//! (collapsed to `SrcIn` / `SrcOut`), mask feathering/expansion, and
//! `Lighten`/`Darken`/`Difference` mask modes (logged once and skipped) are not
//! exposed.

use std::collections::{HashMap, HashSet};

use egui::{Color32, Mesh, Painter, Pos2, Rect, pos2};
use kurbo::{Affine, PathEl, Point};
use peniko::color::{DynamicColor, Srgb};
use velato::{
    Composition, RenderSink, Renderer,
    model::{Content, Layer, Repeater, Shape as LottieShape, Value, fixed},
};

use crate::path_geometry::Pt;
use crate::shape_fill::{fill_contours, fill_contours_shaded, stroke_path};

/// Largest Lottie file accepted, before any parsing.
pub const MAX_LOTTIE_BYTES: usize = 10 * 1024 * 1024;
/// Largest JSON nesting depth accepted.
pub const MAX_JSON_DEPTH: usize = 128;
/// Largest number of JSON value tokens accepted.
pub const MAX_JSON_ELEMENTS: usize = 250_000;
/// Largest composition width or height in pixels.
pub const MAX_COMPOSITION_DIM: u32 = 4096;
/// Largest accepted frame rate.
pub const MAX_FRAME_RATE: f64 = 240.0;
/// Largest span between the first and last composition frame.
pub const MAX_COMPOSITION_FRAMES: f64 = 100_000.0;
/// Largest number of layers accepted.
pub const MAX_LAYERS: usize = 5_000;
/// Largest number of shape nodes accepted in one composition.
pub const MAX_SHAPE_NODES: usize = 100_000;
/// Largest repeater copy count accepted.
pub const MAX_REPEATER_COPIES: f64 = 256.0;
/// Largest precomposition nesting depth accepted.
const MAX_COMPOSITION_NESTING: usize = 64;
/// Most shapes one frame may draw once precompositions and repeaters are
/// expanded. One frame cannot show more than the triangle budget anyway.
pub const MAX_DRAW_WORK: u64 = 500_000;
/// Triangles one animation may draw in one frame before it is skipped.
pub const MAX_TRIANGLES_PER_FRAME: usize = 120_000;

/// Longest edge, in points, used when shading a gradient fill.
const GRADIENT_MAX_EDGE: f32 = 12.0;
/// Largest number of flattened points kept from one animation path.
const MAX_FLATTEN_POINTS: usize = 4_000;
/// Largest number of subpaths kept from one animation path.
const MAX_CONTOURS: usize = 512;
/// Largest number of convex polygons kept for one exact mask/matte clip region.
pub(crate) const MAX_MASK_POLYGONS: usize = 4_096;

/// Lottie mask combination mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LottieMaskMode {
    /// Union with prior masks.
    Add,
    /// Subtract from prior masks or layer bounds.
    Subtract,
    /// Intersect with prior masks.
    Intersect,
    /// Mask is disabled.
    None,
}

/// Mask metadata extracted from Lottie JSON alongside [`Composition`].
#[derive(Debug, Clone)]
pub struct LottieMaskSpec {
    /// Combination mode (`a`/`s`/`i`/`n`).
    pub mode: LottieMaskMode,
    /// Whether the mask's inside and outside are swapped (`inv`).
    pub inverted: bool,
    /// Mask opacity (`0.0..=100.0`).
    pub opacity: Value<f64>,
}

/// Extra Lottie data not exposed on [`velato::Composition`] (`mode`, `inv`, decoded `data:` images).
#[derive(Debug, Clone, Default)]
pub struct LottieExtras {
    /// Mask specs for `composition.layers` (parallel to `composition.layers` and each `layer.masks`).
    pub root_layer_masks: Vec<Vec<LottieMaskSpec>>,
    /// Mask specs for `composition.assets[name]`.
    pub asset_layer_masks: HashMap<String, Vec<Vec<LottieMaskSpec>>>,
    /// Decoded embedded `data:` URI raster images, keyed by `ImageAsset.id`.
    pub decoded_images: HashMap<String, coursecraft_media::Rgba8Image>,
    /// One-time warnings emitted while loading mask metadata or image assets.
    pub warnings: Vec<String>,
}

/// Metadata about a parsed animation, used to size objects and select frames.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LottieInfo {
    /// Authored width in pixels.
    pub width: u32,
    /// Authored height in pixels.
    pub height: u32,
    /// Frames per second.
    pub frame_rate: f64,
    /// First frame.
    pub start_frame: f64,
    /// One past the last frame.
    pub end_frame: f64,
    /// Length in milliseconds at normal speed.
    pub duration_ms: u64,
}

/// Parse a `.json` or `.lottie` file into a composition under the input limits.
///
/// # Errors
/// Returns a human-readable reason when the file is too large, the archive has
/// no animation, the JSON is too deep or too large, or velato rejects it.
pub fn parse_composition(bytes: &[u8]) -> Result<Composition, String> {
    let json = decode_lottie_json(bytes)?;
    let composition = Composition::from_slice(&json).map_err(|e| format!("invalid Lottie: {e}"))?;
    check_composition_limits(&composition)?;
    Ok(composition)
}

/// Parse a `.json` or `.lottie` file into a [`Composition`] and [`LottieExtras`].
///
/// Extracts mask metadata (`mode`, `inv`, `opacity`) and decodes embedded `data:`
/// URI raster images once under `coursecraft-media` limits while refusing
/// external image paths and URLs with a one-time warning.
///
/// # Errors
/// Same reasons as [`parse_composition`].
pub fn parse_lottie(bytes: &[u8]) -> Result<(Composition, LottieExtras), String> {
    let json = decode_lottie_json(bytes)?;
    let composition = Composition::from_slice(&json).map_err(|e| format!("invalid Lottie: {e}"))?;
    check_composition_limits(&composition)?;
    let mut extras = LottieExtras::default();
    if let Ok(schema) = serde_json::from_slice::<velato::schema::Animation>(&json) {
        extras.root_layer_masks = extract_layer_masks(
            &schema.composition.layers,
            &composition.layers,
            &mut extras.warnings,
        );
        if let Some(assets) = &schema.assets {
            for asset in assets {
                if let velato::schema::assets::AnyAsset::Precomposition(precomp) = asset
                    && let Some(model_layers) = composition.assets.get(&precomp.asset.id)
                {
                    let masks = extract_layer_masks(
                        &precomp.composition.layers,
                        model_layers,
                        &mut extras.warnings,
                    );
                    extras
                        .asset_layer_masks
                        .insert(precomp.asset.id.clone(), masks);
                }
            }
        }
    }
    extras.decoded_images = decode_embedded_images(&composition, &mut extras.warnings);
    Ok((composition, extras))
}

fn decode_lottie_json(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if bytes.len() > MAX_LOTTIE_BYTES {
        return Err(format!(
            "file is too large ({} bytes, max {})",
            bytes.len(),
            MAX_LOTTIE_BYTES
        ));
    }
    let json = if is_zip(bytes) {
        dotlottie::read_lottie_animation(bytes)?
    } else {
        bytes.to_vec()
    };
    check_json_limits(&json)?;
    Ok(json)
}

/// Parse only the metadata needed to size and time an animation.
///
/// # Errors
/// Same reasons as [`parse_composition`].
pub fn parse_info(bytes: &[u8]) -> Result<LottieInfo, String> {
    let composition = parse_composition(bytes)?;
    info_of(&composition).ok_or_else(|| "Lottie has no drawable frames".to_string())
}

/// Metadata of an already parsed composition.
#[must_use]
pub fn info_of(composition: &Composition) -> Option<LottieInfo> {
    let width = u32::try_from(composition.width).ok()?;
    let height = u32::try_from(composition.height).ok()?;
    let frame_rate = composition.frame_rate;
    let start = composition.frames.start;
    let end = composition.frames.end;
    if !frame_rate.is_finite()
        || frame_rate <= 0.0
        || frame_rate > MAX_FRAME_RATE
        || !start.is_finite()
        || !end.is_finite()
        || end <= start
    {
        return None;
    }
    let seconds = (end - start) / frame_rate;
    if !seconds.is_finite() || seconds < 0.0 {
        return None;
    }
    let duration_ms = (seconds * 1000.0).round().clamp(1.0, u64::MAX as f64) as u64;
    Some(LottieInfo {
        width,
        height,
        frame_rate,
        start_frame: start,
        end_frame: end,
        duration_ms,
    })
}

/// Frame to draw for `elapsed_ms` at `speed`, looping or holding the last frame.
#[must_use]
pub fn frame_at(info: &LottieInfo, elapsed_ms: u64, speed: f32, loop_playback: bool) -> f64 {
    let speed = coursecraft_course::clamp_lottie_speed(speed) as f64;
    let elapsed = elapsed_ms as f64 / 1000.0;
    let start = info.start_frame;
    let span = info.end_frame - info.start_frame;
    if !span.is_finite() || span <= 0.0 {
        return start;
    }
    let raw = elapsed * speed * info.frame_rate;
    if !raw.is_finite() {
        return start;
    }
    if loop_playback {
        start + raw.rem_euclid(span)
    } else {
        // `end_frame` is exclusive in velato's layer visibility test, so hold
        // just below it rather than at the empty end frame.
        let last = (info.end_frame - 1e-3).max(start);
        (start + raw).min(last)
    }
}

/// Paint `composition` fitted inside `dest`, preserving its aspect ratio.
///
/// Returns `false` when the triangle budget was exceeded and drawing stopped.
pub fn paint_composition(
    painter: &Painter,
    dest: Rect,
    composition: &Composition,
    frame: f64,
    opacity: f32,
    pixels_per_point: f32,
) -> bool {
    paint_composition_with_extras(
        painter,
        dest,
        composition,
        None,
        None,
        frame,
        opacity,
        pixels_per_point,
    )
}

/// Paint `composition` fitted inside `dest` with extracted [`LottieExtras`] and uploaded image textures.
///
/// Returns `false` when the triangle budget was exceeded and drawing stopped.
#[allow(clippy::too_many_arguments)]
pub fn paint_composition_with_extras(
    painter: &Painter,
    dest: Rect,
    composition: &Composition,
    extras: Option<&LottieExtras>,
    image_textures: Option<&HashMap<String, (egui::TextureId, [u32; 2])>>,
    frame: f64,
    opacity: f32,
    pixels_per_point: f32,
) -> bool {
    let Some(info) = info_of(composition) else {
        return true;
    };
    if !dest.is_positive()
        || ![dest.min.x, dest.min.y, dest.max.x, dest.max.y]
            .iter()
            .all(|value| value.is_finite())
    {
        return true;
    }
    let aspect = info.width as f32 / info.height as f32;
    if !aspect.is_finite() || aspect <= 0.0 {
        return true;
    }
    let target = crate::paint::image_dest_rect(dest, (info.width as f32, info.height as f32), None)
        .unwrap_or(dest);
    if !target.is_positive() {
        return true;
    }
    let sx = target.width() as f64 / info.width as f64;
    let sy = target.height() as f64 / info.height as f64;
    if !(sx.is_finite() && sy.is_finite() && sx > 0.0 && sy > 0.0) {
        return true;
    }
    let base = Affine::translate((target.min.x as f64, target.min.y as f64))
        * Affine::scale_non_uniform(sx, sy);
    let alpha = if opacity.is_finite() {
        opacity.clamp(0.0, 1.0) as f64
    } else {
        1.0
    };
    let mut fallback_handles: Vec<egui::TextureHandle> = Vec::new();
    let mut fallback_map: HashMap<String, (egui::TextureId, [u32; 2])> = HashMap::new();
    let tex_map = if let Some(map) = image_textures {
        Some(map)
    } else if composition.images.values().any(|img| img.is_data_url()) {
        let mut warnings = Vec::new();
        let decoded = decode_embedded_images(composition, &mut warnings);
        for (id, rgba) in decoded {
            let size = [rgba.width as usize, rgba.height as usize];
            let image = egui::ColorImage::from_rgba_unmultiplied(size, &rgba.pixels);
            let handle = painter.ctx().load_texture(
                format!("lottie_uncached_{id}"),
                image,
                egui::TextureOptions::LINEAR,
            );
            fallback_map.insert(id, (handle.id(), [rgba.width, rgba.height]));
            fallback_handles.push(handle);
        }
        Some(&fallback_map)
    } else {
        None
    };
    let layer_plan = build_layer_plan(composition, extras, frame);
    let mut sink = EpaintSink::new(
        SinkTarget::Painter(painter.clone()),
        base,
        alpha,
        pixels_per_point,
        frame,
        layer_plan,
        tex_map,
    );
    Renderer::new().append(composition, frame, Affine::IDENTITY, 1.0, &mut sink);
    !sink.warned
}

/// Cache key for a single tessellated Lottie frame rendered at origin `(0, 0)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LottieFrameKey {
    /// Frame quantized to 1/1000th of a frame.
    pub frame_milliframes: i64,
    /// Target width in physical pixels.
    pub width_px: u32,
    /// Target height in physical pixels.
    pub height_px: u32,
    /// Bit representation of `pixels_per_point`.
    pub pixels_per_point_bits: u32,
    /// Quantized opacity byte (`0..=255`).
    pub alpha_byte: u8,
}

/// Cached tessellated meshes for one Lottie frame at origin `(0, 0)`.
#[derive(Clone)]
pub struct CachedLottieFrame {
    /// Key describing the frame, dimensions, DPI scale, and opacity.
    pub key: LottieFrameKey,
    /// Optional local clip rect (relative to `(0, 0)`) paired with each mesh.
    pub shapes: Vec<(Option<Rect>, Mesh)>,
    /// False when the triangle budget was exceeded and drawing stopped early.
    pub within_budget: bool,
}

impl CachedLottieFrame {
    /// Paint the cached meshes translated by `origin`.
    pub fn paint(&self, painter: &Painter, origin: egui::Pos2) {
        let offset = origin.to_vec2();
        let base_clip = painter.clip_rect();
        for (clip, mesh) in &self.shapes {
            let mut translated = mesh.clone();
            for v in &mut translated.vertices {
                v.pos += offset;
            }
            if let Some(c) = clip {
                let target_clip = base_clip.intersect(c.translate(offset));
                painter
                    .with_clip_rect(target_clip)
                    .add(egui::Shape::mesh(translated));
            } else {
                painter.add(egui::Shape::mesh(translated));
            }
        }
    }
}

/// Build a [`LottieFrameKey`] for a given frame, logical target size, DPI scale, and opacity.
#[must_use]
pub fn frame_cache_key(
    frame: f64,
    target_width: f32,
    target_height: f32,
    pixels_per_point: f32,
    opacity: f32,
) -> LottieFrameKey {
    let ppp = if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
        pixels_per_point
    } else {
        1.0
    };
    let alpha = if opacity.is_finite() {
        opacity.clamp(0.0, 1.0)
    } else {
        1.0
    };
    LottieFrameKey {
        frame_milliframes: if frame.is_finite() {
            (frame * 1000.0)
                .round()
                .clamp(i64::MIN as f64, i64::MAX as f64) as i64
        } else {
            0
        },
        width_px: (target_width.max(0.0) * ppp).round() as u32,
        height_px: (target_height.max(0.0) * ppp).round() as u32,
        pixels_per_point_bits: ppp.to_bits(),
        alpha_byte: (alpha * 255.0).round() as u8,
    }
}

/// Tessellate `composition` at `frame` into a [`CachedLottieFrame`] at origin `(0, 0)`.
#[must_use]
pub fn render_composition_cached(
    composition: &Composition,
    info: &LottieInfo,
    target_size: egui::Vec2,
    key: LottieFrameKey,
    opacity: f32,
    pixels_per_point: f32,
) -> CachedLottieFrame {
    render_composition_cached_with_extras(
        composition,
        info,
        None,
        None,
        target_size,
        key,
        opacity,
        pixels_per_point,
    )
}

/// Tessellate `composition` at `frame` with [`LottieExtras`] and uploaded image textures.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn render_composition_cached_with_extras(
    composition: &Composition,
    info: &LottieInfo,
    extras: Option<&LottieExtras>,
    image_textures: Option<&HashMap<String, (egui::TextureId, [u32; 2])>>,
    target_size: egui::Vec2,
    key: LottieFrameKey,
    opacity: f32,
    pixels_per_point: f32,
) -> CachedLottieFrame {
    let sx = target_size.x as f64 / info.width as f64;
    let sy = target_size.y as f64 / info.height as f64;
    if !(sx.is_finite() && sy.is_finite() && sx > 0.0 && sy > 0.0) {
        return CachedLottieFrame {
            key,
            shapes: Vec::new(),
            within_budget: true,
        };
    }
    let base = Affine::scale_non_uniform(sx, sy);
    let alpha = if opacity.is_finite() {
        opacity.clamp(0.0, 1.0) as f64
    } else {
        1.0
    };
    let raw_frame = frame_from_key(key);
    // `end_frame` is exclusive in velato's layer visibility test, so clamp a
    // quantized frame back into the valid drawable range.
    let render_frame = if info.start_frame.is_finite() && info.end_frame.is_finite() {
        let last = (info.end_frame - 1e-3).max(info.start_frame);
        raw_frame.clamp(info.start_frame, last)
    } else {
        raw_frame
    };
    let layer_plan = build_layer_plan(composition, extras, render_frame);
    let mut sink = EpaintSink::new(
        SinkTarget::Record {
            clip: None,
            shapes: Vec::new(),
        },
        base,
        alpha,
        pixels_per_point,
        render_frame,
        layer_plan,
        image_textures,
    );
    Renderer::new().append(composition, render_frame, Affine::IDENTITY, 1.0, &mut sink);
    let within_budget = !sink.warned;
    let shapes = match sink.target {
        SinkTarget::Record { shapes, .. } => shapes,
        SinkTarget::Painter(_) => Vec::new(),
    };
    CachedLottieFrame {
        key,
        shapes,
        within_budget,
    }
}

fn frame_from_key(key: LottieFrameKey) -> f64 {
    key.frame_milliframes as f64 / 1000.0
}

/// Whether two bytes start a ZIP archive (a `.lottie` file).
fn is_zip(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06")
}

// ---------------------------------------------------------------- JSON limits

/// Reject deeply nested or very large JSON before velato's parser sees it.
fn check_json_limits(bytes: &[u8]) -> Result<(), String> {
    let mut depth = 0usize;
    let mut elements = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut expect_value = true;
    for &byte in bytes {
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            continue;
        }
        match byte {
            b'"' => {
                in_string = true;
                if expect_value {
                    elements = elements.saturating_add(1);
                    expect_value = false;
                }
            }
            b'{' | b'[' => {
                depth = depth.saturating_add(1);
                if depth > MAX_JSON_DEPTH {
                    return Err(format!("JSON is nested deeper than {MAX_JSON_DEPTH}"));
                }
                elements = elements.saturating_add(1);
                expect_value = true;
            }
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                expect_value = false;
            }
            b',' => expect_value = true,
            b':' => expect_value = true,
            b'-' | b'0'..=b'9' | b't' | b'f' | b'n' if expect_value => {
                elements = elements.saturating_add(1);
                expect_value = false;
            }
            _ => {}
        }
        if elements > MAX_JSON_ELEMENTS {
            return Err(format!("JSON has more than {MAX_JSON_ELEMENTS} elements"));
        }
    }
    if in_string {
        return Err("JSON string is not closed".to_string());
    }
    if depth != 0 {
        return Err("JSON is not balanced".to_string());
    }
    Ok(())
}

fn check_composition_limits(composition: &Composition) -> Result<(), String> {
    let width = u32::try_from(composition.width).map_err(|_| "composition is too wide")?;
    let height = u32::try_from(composition.height).map_err(|_| "composition is too tall")?;
    if width == 0 || height == 0 || width > MAX_COMPOSITION_DIM || height > MAX_COMPOSITION_DIM {
        return Err(format!(
            "composition size {width}x{height} is outside 1..={MAX_COMPOSITION_DIM}"
        ));
    }
    let rate = composition.frame_rate;
    if !rate.is_finite() || rate <= 0.0 || rate > MAX_FRAME_RATE {
        return Err(format!("frame rate {rate} is outside 0..={MAX_FRAME_RATE}"));
    }
    let start = composition.frames.start;
    let end = composition.frames.end;
    if !start.is_finite() || !end.is_finite() || end <= start {
        return Err("composition has no valid frame range".to_string());
    }
    if end - start > MAX_COMPOSITION_FRAMES {
        return Err(format!(
            "composition has more than {MAX_COMPOSITION_FRAMES} frames"
        ));
    }
    let mut layer_count = composition.layers.len();
    for layers in composition.assets.values() {
        layer_count = layer_count.saturating_add(layers.len());
    }
    if layer_count > MAX_LAYERS {
        return Err(format!("composition has more than {MAX_LAYERS} layers"));
    }
    let mut shape_nodes = 0usize;
    for layer in composition
        .layers
        .iter()
        .chain(composition.assets.values().flatten())
    {
        check_layer_limits(layer, &mut shape_nodes)?;
    }
    check_asset_cycles(composition)?;
    Ok(())
}

fn check_layer_limits(layer: &Layer, shape_nodes: &mut usize) -> Result<(), String> {
    if let Content::Shape(shapes) = &layer.content {
        check_shape_limits(shapes, shape_nodes)?;
    }
    Ok(())
}

fn check_shape_limits(shapes: &[LottieShape], shape_nodes: &mut usize) -> Result<(), String> {
    for shape in shapes {
        *shape_nodes = shape_nodes.saturating_add(1);
        if *shape_nodes > MAX_SHAPE_NODES {
            return Err(format!(
                "composition has more than {MAX_SHAPE_NODES} shape nodes"
            ));
        }
        match shape {
            LottieShape::Group(inner, _) => check_shape_limits(inner, shape_nodes)?,
            LottieShape::Repeater(repeater) => {
                if !repeater_within_limits(repeater) {
                    return Err(format!(
                        "repeater makes more than {MAX_REPEATER_COPIES} copies"
                    ));
                }
            }
            LottieShape::Geometry(_) | LottieShape::Draw(_) | LottieShape::Trim(_) => {}
        }
    }
    Ok(())
}

fn repeater_within_limits(repeater: &Repeater) -> bool {
    let copies_ok = |value: &Value<f64>| match value {
        Value::Fixed(copies) => *copies <= MAX_REPEATER_COPIES,
        Value::Animated(animated) => animated
            .values
            .iter()
            .all(|copies| *copies <= MAX_REPEATER_COPIES),
    };
    match repeater {
        Repeater::Fixed(repeater) => (repeater.copies as f64) <= MAX_REPEATER_COPIES,
        Repeater::Animated(repeater) => copies_ok(&repeater.copies),
    }
}

/// Reject precomposition cycles and animations whose total drawing work is far
/// beyond what one frame can show.
///
/// A diamond of precompositions (each layer instancing the next level twice)
/// has no cycle yet expands to `2^levels` draws, and repeaters multiply: a
/// group with four 256-copy repeaters draws `256^4` shapes. Both are counted
/// here, before anything is painted.
fn check_asset_cycles(composition: &Composition) -> Result<(), String> {
    fn visit(
        name: &str,
        composition: &Composition,
        visiting: &mut HashSet<String>,
        done: &mut HashMap<String, u64>,
        depth: usize,
    ) -> Result<u64, String> {
        if depth > MAX_COMPOSITION_NESTING {
            return Err("precompositions are nested too deeply".to_string());
        }
        if let Some(work) = done.get(name) {
            return Ok(*work);
        }
        if !visiting.insert(name.to_owned()) {
            return Err("precompositions reference each other in a cycle".to_string());
        }
        let mut work = 0u64;
        if let Some(layers) = composition.assets.get(name) {
            work = layers_work(layers, composition, visiting, done, depth)?;
        }
        visiting.remove(name);
        done.insert(name.to_owned(), work);
        Ok(work)
    }
    fn layers_work(
        layers: &[Layer],
        composition: &Composition,
        visiting: &mut HashSet<String>,
        done: &mut HashMap<String, u64>,
        depth: usize,
    ) -> Result<u64, String> {
        let mut total = 0u64;
        for layer in layers {
            let work = match &layer.content {
                Content::Instance { name: child, .. } => {
                    1u64.saturating_add(visit(child, composition, visiting, done, depth + 1)?)
                }
                Content::Shape(shapes) => shape_work(shapes, 1).max(1),
                _ => 1,
            };
            total = total.saturating_add(work);
            if total > MAX_DRAW_WORK {
                return Err(format!(
                    "animation draws more than {MAX_DRAW_WORK} shapes per frame"
                ));
            }
        }
        Ok(total)
    }
    let mut visiting = HashSet::new();
    let mut done = HashMap::new();
    for name in composition.assets.keys() {
        visit(name, composition, &mut visiting, &mut done, 0)?;
    }
    layers_work(
        &composition.layers,
        composition,
        &mut visiting,
        &mut done,
        0,
    )?;
    Ok(())
}

/// Shapes drawn by a shape list. Repeaters in one list multiply each other and
/// every group below them; sibling groups add.
fn shape_work(shapes: &[LottieShape], multiplier: u64) -> u64 {
    let repeat = shapes
        .iter()
        .filter_map(|shape| match shape {
            LottieShape::Repeater(repeater) => Some(repeater_max_copies(repeater)),
            _ => None,
        })
        .fold(1u64, u64::saturating_mul);
    let multiplier = multiplier.saturating_mul(repeat);
    let mut total = 0u64;
    for shape in shapes {
        match shape {
            LottieShape::Group(inner, _) => {
                total = total.saturating_add(shape_work(inner, multiplier));
            }
            LottieShape::Geometry(_) => total = total.saturating_add(multiplier),
            LottieShape::Draw(_) | LottieShape::Trim(_) | LottieShape::Repeater(_) => {}
        }
    }
    total
}

/// Most copies a repeater can make, at least 1.
fn repeater_max_copies(repeater: &Repeater) -> u64 {
    let max = match repeater {
        Repeater::Fixed(repeater) => repeater.copies as f64,
        Repeater::Animated(repeater) => match &repeater.copies {
            Value::Fixed(copies) => *copies,
            Value::Animated(animated) => {
                animated
                    .values
                    .iter()
                    .copied()
                    .fold(
                        0.0_f64,
                        |best, copies| if copies > best { copies } else { best },
                    )
            }
        },
    };
    if max.is_finite() && max >= 1.0 {
        max.min(MAX_REPEATER_COPIES).ceil() as u64
    } else {
        1
    }
}

// ---------------------------------------------------------------- painting

pub(crate) struct Contour {
    pub(crate) points: Vec<Pt>,
    pub(crate) closed: bool,
}

enum SinkTarget {
    Painter(Painter),
    Record {
        clip: Option<Rect>,
        shapes: Vec<(Option<Rect>, Mesh)>,
    },
}

#[derive(Clone, Default)]
struct ClipRegion {
    /// Disjoint convex polygons in screen space, paired with mask alpha (`0.0..=1.0`).
    polys: Vec<(Vec<Pos2>, f32)>,
}

struct LayerPlanEntry {
    masks: Vec<LottieMaskSpec>,
    has_mask_layer: bool,
}

struct LayerGroupState {
    masks: Vec<LottieMaskSpec>,
    mask_cursor: usize,
    expect_matte_isolation: bool,
    outer_mask: Option<ClipRegion>,
    layer_mask: Option<ClipRegion>,
    saved_outer_mask: bool,
}

enum Frame {
    Layer {
        alpha: f32,
    },
    Clip {
        painter: Option<Painter>,
        clip: Option<Rect>,
    },
    MaskScope {
        prev_region: Option<ClipRegion>,
        prev_alpha: f32,
    },
    TrackMatteCapture {
        prev_alpha: f32,
        capturing: bool,
        captured: Vec<Mesh>,
    },
}

struct EpaintSink<'a> {
    target: SinkTarget,
    base: Affine,
    alpha: f32,
    frame: f64,
    stack: Vec<Frame>,
    layer_plan: Vec<LayerPlanEntry>,
    layer_plan_cursor: usize,
    layer_groups: Vec<LayerGroupState>,
    active_mask: Option<ClipRegion>,
    image_textures: Option<&'a HashMap<String, (egui::TextureId, [u32; 2])>>,
    pixels_per_point: f32,
    triangles: usize,
    warned: bool,
}

impl<'a> EpaintSink<'a> {
    fn new(
        target: SinkTarget,
        base: Affine,
        alpha: f64,
        pixels_per_point: f32,
        frame: f64,
        layer_plan: Vec<LayerPlanEntry>,
        image_textures: Option<&'a HashMap<String, (egui::TextureId, [u32; 2])>>,
    ) -> Self {
        Self {
            target,
            base,
            alpha: alpha.clamp(0.0, 1.0) as f32,
            frame,
            stack: Vec::new(),
            layer_plan,
            layer_plan_cursor: 0,
            layer_groups: Vec::new(),
            active_mask: None,
            image_textures,
            pixels_per_point,
            triangles: 0,
            warned: false,
        }
    }

    fn current_clip_bounds(&self) -> Rect {
        match &self.target {
            SinkTarget::Painter(painter) => painter.clip_rect(),
            SinkTarget::Record { clip, .. } => {
                clip.unwrap_or_else(|| Rect::from_min_max(pos2(0.0, 0.0), pos2(0.0, 0.0)))
            }
        }
    }

    fn is_capturing_matte(&self) -> bool {
        self.stack.iter().rev().any(|frame| {
            matches!(
                frame,
                Frame::TrackMatteCapture {
                    capturing: true,
                    ..
                }
            )
        })
    }

    fn emit_mesh(&mut self, mesh: Mesh) {
        let triangles = mesh.indices.len() / 3;
        if triangles == 0 {
            return;
        }
        if self.triangles.saturating_add(triangles) > MAX_TRIANGLES_PER_FRAME {
            if !self.warned {
                log::warn!(
                    "Lottie frame exceeds {MAX_TRIANGLES_PER_FRAME} triangles; skipping the rest"
                );
                self.warned = true;
            }
            return;
        }
        self.triangles = self.triangles.saturating_add(triangles);
        match &mut self.target {
            SinkTarget::Painter(painter) => {
                painter.add(egui::Shape::mesh(mesh));
            }
            SinkTarget::Record { clip, shapes } => {
                shapes.push((*clip, mesh));
            }
        }
    }

    fn add_mesh(&mut self, mesh: Mesh) {
        if mesh.indices.len() < 3 {
            return;
        }
        if let Some(region) = &self.active_mask {
            let clipped_meshes = clip_mesh_with_region(&mesh, region);
            if clipped_meshes.is_empty() {
                return;
            }
            for frame in self.stack.iter_mut().rev() {
                if let Frame::TrackMatteCapture {
                    capturing: true,
                    captured,
                    ..
                } = frame
                {
                    captured.extend(clipped_meshes);
                    return;
                }
            }
            for m in clipped_meshes {
                self.emit_mesh(m);
            }
            return;
        }
        for frame in self.stack.iter_mut().rev() {
            if let Frame::TrackMatteCapture {
                capturing: true,
                captured,
                ..
            } = frame
            {
                captured.push(mesh);
                return;
            }
        }
        self.emit_mesh(mesh);
    }

    fn fill(&mut self, contours: &[Contour], affine: Affine, brush: &peniko::Brush) {
        if self.alpha <= 0.0 || contours.is_empty() {
            return;
        }
        // Track mattes need solid, fringe-free triangles so alpha stays exact
        // and inverted matte boundary extraction is not corrupted by AA fringes.
        let ppp = if self.is_capturing_matte() {
            0.0
        } else {
            self.pixels_per_point
        };
        match brush {
            peniko::Brush::Solid(color) => {
                let Some(color) = solid_color(*color) else {
                    return;
                };
                let color = multiply_alpha(color, self.alpha);
                if color.a() == 0 {
                    return;
                }
                let kept = non_zero_contours(contours);
                let mesh = fill_contours(&kept, color, ppp);
                self.add_mesh(mesh);
            }
            peniko::Brush::Gradient(gradient) => {
                let kept = non_zero_contours(contours);
                let alpha = self.alpha;
                let mesh = fill_contours_shaded(&kept, ppp, GRADIENT_MAX_EDGE, |point| {
                    let color = gradient_color(gradient, affine, point);
                    multiply_alpha(color, alpha)
                });
                self.add_mesh(mesh);
            }
            peniko::Brush::Image(_) => {}
        }
    }

    fn stroke(
        &mut self,
        contours: &[Contour],
        affine: Affine,
        brush: &peniko::Brush,
        stroke: &fixed::Stroke,
    ) {
        let scale = affine_scale(affine);
        let width = (stroke.width * scale) as f32;
        if !width.is_finite() || width <= 0.0 {
            return;
        }
        let color = match brush {
            peniko::Brush::Solid(color) => solid_color(*color),
            peniko::Brush::Gradient(gradient) => {
                let bbox = contour_bounds(contours);
                bbox.map(|rect| {
                    gradient_color(gradient, affine, (rect.center().x, rect.center().y))
                })
            }
            peniko::Brush::Image(_) => None,
        };
        let Some(color) = color else {
            return;
        };
        let color = multiply_alpha(color, self.alpha);
        if color.a() == 0 {
            return;
        }
        let ppp = if self.is_capturing_matte() {
            0.0
        } else {
            self.pixels_per_point
        };
        let dash = dash_style(stroke);
        for contour in contours {
            if contour.points.len() < 2 {
                continue;
            }
            let mesh = stroke_path(&contour.points, contour.closed, color, width, dash, ppp);
            self.add_mesh(mesh);
        }
    }
}

impl RenderSink for EpaintSink<'_> {
    fn begin_layer_group(&mut self, _name: &str, _index: usize) {
        if self.layer_plan.is_empty() {
            return;
        }
        let entry = self
            .layer_plan
            .get(self.layer_plan_cursor)
            .map(|plan| LayerGroupState {
                masks: plan.masks.clone(),
                mask_cursor: 0,
                expect_matte_isolation: plan.has_mask_layer,
                outer_mask: None,
                layer_mask: None,
                saved_outer_mask: false,
            })
            .unwrap_or(LayerGroupState {
                masks: Vec::new(),
                mask_cursor: 0,
                expect_matte_isolation: false,
                outer_mask: None,
                layer_mask: None,
                saved_outer_mask: false,
            });
        self.layer_plan_cursor = self.layer_plan_cursor.saturating_add(1);
        self.layer_groups.push(entry);
    }

    fn end_layer_group(&mut self) {
        if self.layer_plan.is_empty() {
            return;
        }
        self.layer_groups.pop();
    }

    fn push_layer(
        &mut self,
        blend: impl Into<peniko::BlendMode>,
        alpha: f32,
        _transform: Affine,
        _shape: &impl kurbo::Shape,
    ) {
        let blend: peniko::BlendMode = blend.into();
        let next_alpha = if alpha.is_finite() {
            (self.alpha * alpha.clamp(0.0, 1.0)).clamp(0.0, 1.0)
        } else {
            self.alpha
        };
        if matches!(
            blend.compose,
            peniko::Compose::SrcIn | peniko::Compose::SrcOut
        ) {
            let mut captured = Vec::new();
            for frame in self.stack.iter_mut().rev() {
                if let Frame::TrackMatteCapture {
                    capturing,
                    captured: buf,
                    ..
                } = frame
                    && *capturing
                {
                    *capturing = false;
                    captured = std::mem::take(buf);
                    break;
                }
            }
            let bounds = self.current_clip_bounds();
            let inverted = blend.compose == peniko::Compose::SrcOut;
            let matte_region = build_track_matte_region(&captured, bounds, inverted);
            let combined = match &self.active_mask {
                Some(outer) => intersect_regions(outer, &matte_region),
                None => matte_region,
            };
            let prev_region = self.active_mask.replace(combined);
            self.stack.push(Frame::MaskScope {
                prev_region,
                prev_alpha: self.alpha,
            });
            self.alpha = next_alpha;
            return;
        }
        if let Some(group) = self.layer_groups.last_mut()
            && group.expect_matte_isolation
        {
            group.expect_matte_isolation = false;
            self.stack.push(Frame::TrackMatteCapture {
                prev_alpha: self.alpha,
                capturing: true,
                captured: Vec::new(),
            });
            self.alpha = next_alpha;
            return;
        }
        self.stack.push(Frame::Layer { alpha: self.alpha });
        self.alpha = next_alpha;
    }

    fn push_clip_layer(&mut self, transform: Affine, shape: &impl kurbo::Shape) {
        let affine = self.base * transform;
        let mask_info = self.layer_groups.last_mut().and_then(|group| {
            if group.mask_cursor < group.masks.len() {
                let spec = group.masks[group.mask_cursor].clone();
                let total_masks = group.masks.len();
                group.mask_cursor += 1;
                Some((spec, total_masks))
            } else {
                None
            }
        });
        if let Some((spec, total_masks)) = mask_info {
            if spec.mode == LottieMaskMode::None {
                self.stack.push(Frame::Layer { alpha: self.alpha });
                return;
            }
            let raw_opacity = spec.opacity.evaluate(self.frame) / 100.0;
            let opacity = if raw_opacity.is_finite() {
                raw_opacity.clamp(0.0, 1.0) as f32
            } else {
                1.0
            };
            if total_masks == 1
                && self.active_mask.is_none()
                && !self.is_capturing_matte()
                && spec.mode == LottieMaskMode::Add
                && !spec.inverted
                && opacity >= 1.0 - 1e-4
                && is_axis_aligned_rect(shape, affine)
            {
                self.push_rect_clip(shape, affine);
                return;
            }
            let bounds = self.current_clip_bounds();
            let (outer_mask, prev_layer_mask) = if let Some(group) = self.layer_groups.last_mut() {
                if !group.saved_outer_mask {
                    group.outer_mask = self.active_mask.clone();
                    group.saved_outer_mask = true;
                }
                (group.outer_mask.clone(), group.layer_mask.clone())
            } else {
                (self.active_mask.clone(), None)
            };
            let next_layer_mask = build_mask_region(
                prev_layer_mask.as_ref(),
                shape,
                affine,
                &spec,
                opacity,
                bounds,
                self.pixels_per_point,
            );
            if let Some(group) = self.layer_groups.last_mut() {
                group.layer_mask = Some(next_layer_mask.clone());
            }
            let combined = match outer_mask {
                Some(ref outer) => intersect_regions(outer, &next_layer_mask),
                None => next_layer_mask,
            };
            let prev_region = self.active_mask.replace(combined);
            self.stack.push(Frame::MaskScope {
                prev_region,
                prev_alpha: self.alpha,
            });
            return;
        }
        if self.is_capturing_matte() {
            let bounds = self.current_clip_bounds();
            let spec = LottieMaskSpec {
                mode: LottieMaskMode::Add,
                inverted: false,
                opacity: Value::Fixed(100.0),
            };
            let clip_region = build_mask_region(
                None,
                shape,
                affine,
                &spec,
                1.0,
                bounds,
                self.pixels_per_point,
            );
            let combined = match &self.active_mask {
                Some(outer) => intersect_regions(outer, &clip_region),
                None => clip_region,
            };
            let prev_region = self.active_mask.replace(combined);
            self.stack.push(Frame::MaskScope {
                prev_region,
                prev_alpha: self.alpha,
            });
            return;
        }
        self.push_rect_clip(shape, affine);
    }

    fn pop_layer(&mut self) {
        match self.stack.pop() {
            Some(Frame::Layer { alpha }) => {
                self.alpha = alpha;
            }
            Some(Frame::Clip { painter, clip }) => match &mut self.target {
                SinkTarget::Painter(cur) => {
                    if let Some(prev) = painter {
                        *cur = prev;
                    }
                }
                SinkTarget::Record { clip: cur, .. } => {
                    *cur = clip;
                }
            },
            Some(Frame::MaskScope {
                prev_region,
                prev_alpha,
            }) => {
                self.active_mask = prev_region;
                self.alpha = prev_alpha;
            }
            Some(Frame::TrackMatteCapture { prev_alpha, .. }) => {
                self.alpha = prev_alpha;
            }
            None => {}
        }
    }

    fn draw(
        &mut self,
        stroke: Option<&fixed::Stroke>,
        transform: Affine,
        brush: &fixed::Brush,
        shape: &impl kurbo::Shape,
    ) {
        // Once the triangle budget is spent nothing more is drawn, so skip the
        // flattening and triangulation too.
        if self.alpha <= 0.0 || self.warned {
            return;
        }
        let affine = self.base * transform;
        if !affine.is_finite() {
            return;
        }
        let tolerance = flatten_tolerance(affine, self.pixels_per_point);
        let contours = flatten_shape(shape, affine, tolerance);
        if contours.is_empty() {
            return;
        }
        match stroke {
            Some(stroke) => self.stroke(&contours, affine, brush, stroke),
            None => self.fill(&contours, affine, brush),
        }
    }

    fn draw_image(&mut self, image: &velato::model::ImageAsset, transform: Affine, alpha: f64) {
        if self.alpha <= 0.0 || self.warned {
            return;
        }
        let Some(textures) = self.image_textures else {
            return;
        };
        let Some(&(texture_id, [tex_w, tex_h])) = textures.get(&image.id) else {
            return;
        };
        let img_alpha = if alpha.is_finite() {
            alpha.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let eff_alpha = (f64::from(self.alpha) * img_alpha).clamp(0.0, 1.0) as f32;
        if eff_alpha <= 0.0 {
            return;
        }
        let w = image.width.unwrap_or(f64::from(tex_w));
        let h = image.height.unwrap_or(f64::from(tex_h));
        if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
            return;
        }
        let affine = self.base * transform;
        if !affine.is_finite() {
            return;
        }
        let p0 = transform_point(affine, Point::new(0.0, 0.0));
        let p1 = transform_point(affine, Point::new(w, 0.0));
        let p2 = transform_point(affine, Point::new(w, h));
        let p3 = transform_point(affine, Point::new(0.0, h));
        let corners = [p0, p1, p2, p3];
        if corners
            .iter()
            .any(|&(x, y)| !x.is_finite() || !y.is_finite())
        {
            return;
        }
        let color = Color32::WHITE.linear_multiply(eff_alpha);
        let mut mesh = Mesh::with_texture(texture_id);
        mesh.vertices = vec![
            egui::epaint::Vertex {
                pos: pos2(p0.0, p0.1),
                uv: pos2(0.0, 0.0),
                color,
            },
            egui::epaint::Vertex {
                pos: pos2(p1.0, p1.1),
                uv: pos2(1.0, 0.0),
                color,
            },
            egui::epaint::Vertex {
                pos: pos2(p2.0, p2.1),
                uv: pos2(1.0, 1.0),
                color,
            },
            egui::epaint::Vertex {
                pos: pos2(p3.0, p3.1),
                uv: pos2(0.0, 1.0),
                color,
            },
        ];
        mesh.indices = vec![0, 1, 2, 0, 2, 3];
        self.add_mesh(mesh);
    }
}

impl EpaintSink<'_> {
    fn push_rect_clip(&mut self, shape: &impl kurbo::Shape, affine: Affine) {
        let bbox = shape_bbox(shape, affine);
        match &mut self.target {
            SinkTarget::Painter(painter) => {
                let clip = bbox.map_or_else(
                    || Rect::from_min_max(pos2(0.0, 0.0), pos2(0.0, 0.0)),
                    |rect| painter.clip_rect().intersect(rect),
                );
                let prev = std::mem::replace(painter, painter.with_clip_rect(clip));
                self.stack.push(Frame::Clip {
                    painter: Some(prev),
                    clip: None,
                });
            }
            SinkTarget::Record { clip, .. } => {
                let new_clip = bbox.map_or_else(
                    || Rect::from_min_max(pos2(0.0, 0.0), pos2(0.0, 0.0)),
                    |rect| clip.map_or(rect, |cur| cur.intersect(rect)),
                );
                let prev_clip = *clip;
                *clip = Some(new_clip);
                self.stack.push(Frame::Clip {
                    painter: None,
                    clip: prev_clip,
                });
            }
        }
    }
}

pub(crate) fn flatten_tolerance(affine: Affine, pixels_per_point: f32) -> f64 {
    let scale = affine_scale(affine).max(1e-6);
    let pixel = if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
        0.5 / f64::from(pixels_per_point)
    } else {
        0.5
    };
    (pixel / scale).clamp(1e-3, 4.0)
}

fn affine_scale(affine: Affine) -> f64 {
    let [a, b, c, d, _, _] = affine.as_coeffs();
    let sx = a.hypot(b);
    let sy = c.hypot(d);
    let scale = sx.max(sy);
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

fn shape_bbox(shape: &impl kurbo::Shape, affine: Affine) -> Option<Rect> {
    // Walk the path elements ourselves rather than using kurbo's
    // `bounding_box`, which documents a panic when a slice starts with
    // `ClosePath`. Control points overestimate a clip slightly, which is fine.
    let mut min = (f64::INFINITY, f64::INFINITY);
    let mut max = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut saw = false;
    let mut count = 0usize;
    let mut extend = |point: Point| {
        let p = affine * point;
        if p.x.is_finite() && p.y.is_finite() {
            min.0 = min.0.min(p.x);
            min.1 = min.1.min(p.y);
            max.0 = max.0.max(p.x);
            max.1 = max.1.max(p.y);
            saw = true;
        }
    };
    for element in shape.path_elements(0.5) {
        count = count.saturating_add(1);
        if count > MAX_FLATTEN_POINTS {
            break;
        }
        match element {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => extend(p),
            PathEl::QuadTo(c, p) => {
                extend(c);
                extend(p);
            }
            PathEl::CurveTo(c1, c2, p) => {
                extend(c1);
                extend(c2);
                extend(p);
            }
            PathEl::ClosePath => {}
        }
    }
    if !saw {
        return None;
    }
    Some(Rect::from_min_max(
        pos2(min.0 as f32, min.1 as f32),
        pos2(max.0 as f32, max.1 as f32),
    ))
}

pub(crate) fn flatten_shape(
    shape: &impl kurbo::Shape,
    affine: Affine,
    tolerance: f64,
) -> Vec<Contour> {
    let mut contours: Vec<Contour> = Vec::new();
    let mut current: Vec<Pt> = Vec::new();
    let mut total = 0usize;
    let push = |current: &mut Vec<Pt>, closed: bool, contours: &mut Vec<Contour>| {
        if current.len() >= if closed { 3 } else { 2 } {
            contours.push(Contour {
                points: std::mem::take(current),
                closed,
            });
        } else {
            current.clear();
        }
    };
    kurbo::flatten(shape.path_elements(tolerance), tolerance, |el| match el {
        PathEl::MoveTo(p) => {
            push(&mut current, false, &mut contours);
            if total < MAX_FLATTEN_POINTS {
                current.push(transform_point(affine, p));
                total = total.saturating_add(1);
            }
        }
        PathEl::LineTo(p) => {
            if current.is_empty() {
                if total < MAX_FLATTEN_POINTS {
                    current.push(transform_point(affine, p));
                    total = total.saturating_add(1);
                }
            } else if total < MAX_FLATTEN_POINTS {
                current.push(transform_point(affine, p));
                total = total.saturating_add(1);
            }
        }
        PathEl::ClosePath => {
            if let Some(&first) = current.first()
                && current.last().copied() != Some(first)
                && total < MAX_FLATTEN_POINTS
            {
                current.push(first);
                total = total.saturating_add(1);
            }
            push(&mut current, true, &mut contours);
        }
        PathEl::QuadTo(..) | PathEl::CurveTo(..) => {
            // `kurbo::flatten` converts curves to lines.
        }
    });
    push(&mut current, false, &mut contours);
    contours.truncate(MAX_CONTOURS);
    contours
}

fn transform_point(affine: Affine, point: Point) -> Pt {
    let p = affine * point;
    (p.x as f32, p.y as f32)
}

fn signed_area(points: &[Pt]) -> f32 {
    let mut sum = 0.0f32;
    for (i, &a) in points.iter().enumerate() {
        let Some(&b) = points.get((i + 1) % points.len()) else {
            continue;
        };
        sum += a.0 * b.1 - a.1 * b.0;
    }
    sum * 0.5
}

fn point_in_polygon(point: Pt, poly: &[Pt]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let mut inside = false;
    for (i, &a) in poly.iter().enumerate() {
        let Some(&b) = poly.get((i + 1) % poly.len()) else {
            continue;
        };
        if (a.1 > point.1) != (b.1 > point.1) {
            let dy = b.1 - a.1;
            if dy.abs() <= f32::EPSILON {
                continue;
            }
            let x = a.0 + (point.1 - a.1) / dy * (b.0 - a.0);
            if point.0 < x {
                inside = !inside;
            }
        }
    }
    inside
}

/// Drop contours that wind the same way as their nearest kept parent.
///
/// The result, filled with the even-odd triangulator, covers the same area as
/// non-zero filling. Same-direction nesting is already filled by its parent;
/// opposite-direction nesting is a hole.
pub(crate) fn non_zero_contours(contours: &[Contour]) -> Vec<Vec<Pt>> {
    if contours.len() <= 1 {
        return contours
            .iter()
            .map(|contour| contour.points.clone())
            .collect();
    }
    let mut order: Vec<usize> = (0..contours.len()).collect();
    order.sort_by(|&a, &b| {
        signed_area(&contours[b].points)
            .abs()
            .total_cmp(&signed_area(&contours[a].points).abs())
    });
    let mut kept: Vec<(usize, bool)> = Vec::new(); // (index, ccw)
    for index in order {
        let Some(contour) = contours.get(index) else {
            continue;
        };
        let Some(&sample) = contour.points.first() else {
            continue;
        };
        let ccw = signed_area(&contour.points) >= 0.0;
        let mut parent: Option<usize> = None;
        let mut parent_area = f32::INFINITY;
        for (kept_index, _) in &kept {
            let Some(other) = contours.get(*kept_index) else {
                continue;
            };
            let area = signed_area(&other.points).abs();
            if area < parent_area && point_in_polygon(sample, &other.points) {
                parent = Some(*kept_index);
                parent_area = area;
            }
        }
        let parent_ccw = parent
            .and_then(|parent| contours.get(parent))
            .map(|parent| signed_area(&parent.points) >= 0.0);
        if parent_ccw.is_some_and(|parent_ccw| parent_ccw == ccw) {
            continue;
        }
        kept.push((index, ccw));
    }
    kept.sort_by_key(|(index, _)| *index);
    kept.into_iter()
        .filter_map(|(index, _)| contours.get(index).map(|contour| contour.points.clone()))
        .collect()
}

fn contour_bounds(contours: &[Contour]) -> Option<Rect> {
    let mut min = (f32::INFINITY, f32::INFINITY);
    let mut max = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    for contour in contours {
        for &(x, y) in &contour.points {
            if !x.is_finite() || !y.is_finite() {
                continue;
            }
            min.0 = min.0.min(x);
            min.1 = min.1.min(y);
            max.0 = max.0.max(x);
            max.1 = max.1.max(y);
        }
    }
    (min.0.is_finite() && min.1.is_finite() && max.0.is_finite() && max.1.is_finite())
        .then(|| Rect::from_min_max(pos2(min.0, min.1), pos2(max.0, max.1)))
}

fn dash_style(stroke: &fixed::Stroke) -> coursecraft_course::DashStyle {
    let Some(pattern) = stroke.dash_pattern.first() else {
        return coursecraft_course::DashStyle::Solid;
    };
    if !pattern.is_finite() || *pattern <= 0.0 {
        return coursecraft_course::DashStyle::Solid;
    }
    let second = stroke.dash_pattern.get(1).copied().unwrap_or(0.0);
    if second.is_finite() && second >= 0.0 && (*pattern - second).abs() <= pattern * 0.25 {
        coursecraft_course::DashStyle::Dot
    } else {
        coursecraft_course::DashStyle::Dash
    }
}

fn solid_color(color: peniko::Color) -> Option<Color32> {
    let [r, g, b, a] = color.components;
    if ![r, g, b, a].iter().all(|v| v.is_finite()) {
        return None;
    }
    Some(Color32::from_rgba_unmultiplied(
        (r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (b.clamp(0.0, 1.0) * 255.0).round() as u8,
        (a.clamp(0.0, 1.0) * 255.0).round() as u8,
    ))
}

fn dynamic_color(color: DynamicColor) -> Color32 {
    solid_color(color.to_alpha_color::<Srgb>()).unwrap_or(Color32::TRANSPARENT)
}

fn multiply_alpha(color: Color32, alpha: f32) -> Color32 {
    if !alpha.is_finite() {
        return color;
    }
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    let a = (f32::from(a) * alpha.clamp(0.0, 1.0))
        .round()
        .clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn sample_stops(stops: &peniko::ColorStops, t: f64) -> Color32 {
    let Some(first) = stops.first() else {
        return Color32::TRANSPARENT;
    };
    let t = if t.is_finite() { t } else { 0.0 };
    let first_offset = f64::from(first.offset);
    if t <= first_offset {
        return dynamic_color(first.color);
    }
    for pair in stops.as_slice().windows(2) {
        let (Some(a), Some(b)) = (pair.first(), pair.get(1)) else {
            continue;
        };
        let (a_off, b_off) = (f64::from(a.offset), f64::from(b.offset));
        if t <= b_off {
            let span = b_off - a_off;
            let f = if span.abs() <= 1e-9 {
                1.0
            } else {
                ((t - a_off) / span).clamp(0.0, 1.0)
            };
            return mix_color(dynamic_color(a.color), dynamic_color(b.color), f as f32);
        }
    }
    stops
        .last()
        .map_or(dynamic_color(first.color), |stop| dynamic_color(stop.color))
}

fn mix_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let [ar, ag, ab, aa] = a.to_srgba_unmultiplied();
    let [br, bg, bb, ba] = b.to_srgba_unmultiplied();
    let mix = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgba_unmultiplied(mix(ar, br), mix(ag, bg), mix(ab, bb), mix(aa, ba))
}

fn gradient_color(gradient: &peniko::Gradient, affine: Affine, point: Pt) -> Color32 {
    let p = Point::new(point.0 as f64, point.1 as f64);
    let raw = match gradient.kind {
        peniko::GradientKind::Linear(position) => {
            let start = affine * position.start;
            let end = affine * position.end;
            let dx = end.x - start.x;
            let dy = end.y - start.y;
            let denom = dx * dx + dy * dy;
            if denom <= 1e-12 {
                0.0
            } else {
                ((p.x - start.x) * dx + (p.y - start.y) * dy) / denom
            }
        }
        peniko::GradientKind::Radial(position) => {
            let center = affine * position.end_center;
            let radius = f64::from(position.end_radius) * affine_scale(affine);
            if !radius.is_finite() || radius <= 1e-9 {
                0.0
            } else {
                let dx = p.x - center.x;
                let dy = p.y - center.y;
                (dx * dx + dy * dy).sqrt() / radius
            }
        }
        peniko::GradientKind::Sweep(position) => {
            let center = affine * position.center;
            let angle = (p.y - center.y).atan2(p.x - center.x);
            let start = f64::from(position.start_angle);
            let end = f64::from(position.end_angle);
            let span = end - start;
            if span.abs() <= 1e-9 {
                0.0
            } else {
                (angle - start) / span
            }
        }
    };
    let t = match gradient.extend {
        peniko::Extend::Pad => raw.clamp(0.0, 1.0),
        peniko::Extend::Repeat => raw.rem_euclid(1.0),
        peniko::Extend::Reflect => {
            let v = raw.rem_euclid(2.0);
            if v <= 1.0 { v } else { 2.0 - v }
        }
    };
    sample_stops(&gradient.stops, t)
}

// ---------------------------------------------------------------- masks & images

fn extract_layer_masks(
    schema_layers: &[velato::schema::layers::AnyLayer],
    model_layers: &[Layer],
    warnings: &mut Vec<String>,
) -> Vec<Vec<LottieMaskSpec>> {
    use velato::schema::constants::mask_mode::MaskMode;
    use velato::schema::layers::AnyLayer;

    let mut out = Vec::with_capacity(model_layers.len());
    for (schema_layer, model_layer) in schema_layers.iter().zip(model_layers.iter()) {
        let schema_masks = match schema_layer {
            AnyLayer::Null(l) => l.visual_layer.masks_properties.as_deref(),
            AnyLayer::Precomposition(l) => l.visual_layer.masks_properties.as_deref(),
            AnyLayer::Shape(l) => l.visual_layer.masks_properties.as_deref(),
            AnyLayer::Solid(l) => l.visual_layer.masks_properties.as_deref(),
            AnyLayer::Image(l) => l.visual_layer.masks_properties.as_deref(),
        };
        let mut specs = Vec::with_capacity(model_layer.masks.len());
        if let Some(schema_masks) = schema_masks {
            let mut model_iter = model_layer.masks.iter();
            for sm in schema_masks {
                if sm.shape.is_none() {
                    continue;
                }
                let Some(mm) = model_iter.next() else {
                    break;
                };
                let mode = match sm.mode {
                    None | Some(MaskMode::Add) => LottieMaskMode::Add,
                    Some(MaskMode::Subtract) => LottieMaskMode::Subtract,
                    Some(MaskMode::Intersect) => LottieMaskMode::Intersect,
                    Some(MaskMode::None) => LottieMaskMode::None,
                    Some(MaskMode::Lighten | MaskMode::Darken | MaskMode::Difference) => {
                        let msg =
                            "unsupported Lottie mask mode (Lighten/Darken/Difference); skipping mask"
                                .to_string();
                        if !warnings.contains(&msg) {
                            warnings.push(msg);
                        }
                        LottieMaskMode::None
                    }
                };
                specs.push(LottieMaskSpec {
                    mode,
                    inverted: sm.inverted.unwrap_or(false),
                    opacity: mm.opacity.clone(),
                });
            }
        }
        while specs.len() < model_layer.masks.len() {
            let mm = &model_layer.masks[specs.len()];
            specs.push(LottieMaskSpec {
                mode: LottieMaskMode::Add,
                inverted: false,
                opacity: mm.opacity.clone(),
            });
        }
        out.push(specs);
    }
    out
}

fn build_layer_plan(
    composition: &Composition,
    extras: Option<&LottieExtras>,
    frame: f64,
) -> Vec<LayerPlanEntry> {
    let any_masks = composition
        .layers
        .iter()
        .chain(composition.assets.values().flatten())
        .any(|l| !l.masks.is_empty() || l.mask_layer.is_some());
    if !any_masks {
        return Vec::new();
    }

    #[allow(clippy::too_many_arguments)]
    fn visit(
        composition: &Composition,
        extras: Option<&LottieExtras>,
        layer_set: &[Layer],
        layer_idx: usize,
        layer: &Layer,
        frame: f64,
        depth: usize,
        asset_name: Option<&str>,
        out: &mut Vec<LayerPlanEntry>,
    ) {
        let masks = if let Some(ext) = extras {
            let slice = match asset_name {
                None => ext.root_layer_masks.get(layer_idx),
                Some(name) => ext
                    .asset_layer_masks
                    .get(name)
                    .and_then(|v| v.get(layer_idx)),
            };
            if let Some(specs) = slice
                && specs.len() == layer.masks.len()
            {
                specs.clone()
            } else {
                default_mask_specs(layer)
            }
        } else {
            default_mask_specs(layer)
        };
        out.push(LayerPlanEntry {
            masks,
            has_mask_layer: matches!(
                layer.mask_layer,
                Some((mode, _))
                    if matches!(mode.compose, peniko::Compose::SrcIn | peniko::Compose::SrcOut)
            ),
        });
        if depth >= MAX_COMPOSITION_NESTING {
            return;
        }
        if let Some((_, mask_index)) = layer.mask_layer
            && let Some(mask_layer) = layer_set.get(mask_index)
            && mask_layer.frames.contains(&frame)
        {
            visit(
                composition,
                extras,
                layer_set,
                mask_index,
                mask_layer,
                frame,
                depth + 1,
                asset_name,
                out,
            );
        }
        if let Content::Instance { name, .. } = &layer.content
            && let Some(asset_layers) = composition.assets.get(name)
        {
            let asset_frame = frame / layer.stretch + (-layer.start_frame / layer.stretch);
            for (idx, asset_layer) in asset_layers.iter().enumerate().rev() {
                if !asset_layer.is_mask && asset_layer.frames.contains(&asset_frame) {
                    visit(
                        composition,
                        extras,
                        asset_layers,
                        idx,
                        asset_layer,
                        asset_frame,
                        depth + 1,
                        Some(name.as_str()),
                        out,
                    );
                }
            }
        }
    }

    let mut out = Vec::new();
    for (idx, layer) in composition.layers.iter().enumerate().rev() {
        if !layer.is_mask && layer.frames.contains(&frame) {
            visit(
                composition,
                extras,
                &composition.layers,
                idx,
                layer,
                frame,
                0,
                None,
                &mut out,
            );
        }
    }
    out
}

fn default_mask_specs(layer: &Layer) -> Vec<LottieMaskSpec> {
    layer
        .masks
        .iter()
        .map(|m| LottieMaskSpec {
            mode: LottieMaskMode::Add,
            inverted: false,
            opacity: m.opacity.clone(),
        })
        .collect()
}

/// Decode all embedded `data:` URI raster images in `composition` under `coursecraft-media`
/// per-image and cumulative byte limits; external paths and URLs are refused and recorded
/// in `warnings`.
pub(crate) fn decode_embedded_images(
    composition: &Composition,
    warnings: &mut Vec<String>,
) -> HashMap<String, coursecraft_media::Rgba8Image> {
    decode_embedded_images_with_limits(composition, coursecraft_media::Limits::default(), warnings)
}

pub(crate) fn decode_embedded_images_with_limits(
    composition: &Composition,
    base_limits: coursecraft_media::Limits,
    warnings: &mut Vec<String>,
) -> HashMap<String, coursecraft_media::Rgba8Image> {
    let mut decoded = HashMap::new();
    if composition.images.is_empty() {
        return decoded;
    }
    let mut ids: Vec<&String> = composition.images.keys().collect();
    ids.sort();
    let mut remaining_bytes = base_limits.max_decoded_bytes;
    for id in ids {
        let Some(asset) = composition.images.get(id) else {
            continue;
        };
        if !asset.is_data_url() {
            warnings.push(format!(
                "refused external Lottie image '{}' ({})",
                asset.id,
                asset.location()
            ));
            continue;
        }
        let raw = match parse_data_uri_image(&asset.file_name) {
            Ok(bytes) => bytes,
            Err(reason) => {
                warnings.push(format!("Lottie image '{}' ignored: {reason}", asset.id));
                continue;
            }
        };
        if remaining_bytes < 4 {
            warnings.push(format!(
                "Lottie image '{}' skipped: cumulative decoded image byte budget exhausted",
                asset.id
            ));
            continue;
        }
        let per_image_limits = coursecraft_media::Limits {
            max_width: base_limits.max_width,
            max_height: base_limits.max_height,
            max_decoded_bytes: remaining_bytes,
        };
        match coursecraft_media::decode_image(&raw, &per_image_limits) {
            Ok(img) => {
                let bytes = u64::from(img.width)
                    .saturating_mul(u64::from(img.height))
                    .saturating_mul(4);
                remaining_bytes = remaining_bytes.saturating_sub(bytes);
                decoded.insert(asset.id.clone(), img);
            }
            Err(err) => {
                warnings.push(format!(
                    "Lottie image '{}' failed to decode: {err}",
                    asset.id
                ));
            }
        }
    }
    decoded
}

fn parse_data_uri_image(uri: &str) -> Result<Vec<u8>, String> {
    let rest = if uri
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("data:"))
    {
        &uri[5..]
    } else {
        return Err("not a data URI".to_string());
    };
    let Some((header, payload)) = rest.split_once(',') else {
        return Err("malformed data URI".to_string());
    };
    let header_bytes = header.as_bytes();
    let Some(suffix_start) = header_bytes.len().checked_sub(7) else {
        return Err("only base64 data URIs are supported".to_string());
    };
    if !header_bytes[suffix_start..].eq_ignore_ascii_case(b";base64") {
        return Err("only base64 data URIs are supported".to_string());
    }
    let media_type = header.get(..suffix_start).unwrap_or("").trim();
    let mime = media_type.split(';').next().unwrap_or("").trim();
    if mime.eq_ignore_ascii_case("image/svg+xml") {
        return Err("SVG data URIs are not supported".to_string());
    }
    let allowed_mime = mime.is_empty()
        || mime.eq_ignore_ascii_case("image/png")
        || mime.eq_ignore_ascii_case("image/jpeg")
        || mime.eq_ignore_ascii_case("image/jpg")
        || mime.eq_ignore_ascii_case("image/webp")
        || mime.eq_ignore_ascii_case("image/gif");
    if !allowed_mime {
        return Err(format!("unsupported image media type '{mime}'"));
    }
    decode_base64(payload)
}

fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity((input.len() / 4).saturating_mul(3).min(MAX_LOTTIE_BYTES));
    let mut buf = 0u32;
    let mut bits = 0u8;
    let mut padding = 0u8;
    for &b in input.as_bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            padding = padding.saturating_add(1);
            if padding > 2 {
                return Err("invalid base64 padding".to_string());
            }
            continue;
        }
        if padding > 0 {
            return Err("invalid base64 data after padding".to_string());
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err("invalid base64 character".to_string()),
        };
        buf = (buf << 6) | u32::from(val);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            if out.len() >= MAX_LOTTIE_BYTES {
                return Err("decoded data URI exceeds size limit".to_string());
            }
            out.push((buf >> bits) as u8);
            buf &= (1u32 << bits) - 1;
        }
    }
    if bits > 0 && buf != 0 {
        // Ignore trailing non-zero padding bits only if standard-padded; reject truncated sextet.
        if padding == 0 && bits >= 6 {
            return Err("truncated base64 data".to_string());
        }
    }
    Ok(out)
}

fn is_axis_aligned_rect(shape: &impl kurbo::Shape, affine: Affine) -> bool {
    if !affine.is_finite() {
        return false;
    }
    let [_, b, c, _, _, _] = affine.as_coeffs();
    if b.abs() > 1e-6 || c.abs() > 1e-6 {
        return false;
    }
    if let Some(rect) = shape.as_rect() {
        return rect.x0.is_finite()
            && rect.y0.is_finite()
            && rect.x1.is_finite()
            && rect.y1.is_finite();
    }
    let mut pts: Vec<Point> = Vec::with_capacity(5);
    let mut closed = false;
    for el in shape.path_elements(0.5) {
        if closed {
            return false;
        }
        match el {
            PathEl::MoveTo(p) => {
                if !pts.is_empty() || !p.x.is_finite() || !p.y.is_finite() {
                    return false;
                }
                pts.push(p);
            }
            PathEl::LineTo(p) => {
                if pts.len() >= 5 || !p.x.is_finite() || !p.y.is_finite() {
                    return false;
                }
                pts.push(p);
            }
            PathEl::ClosePath => {
                closed = true;
            }
            PathEl::QuadTo(..) | PathEl::CurveTo(..) => return false,
        }
    }
    if pts.len() == 5 && pts.first() == pts.last() {
        pts.pop();
    }
    if pts.len() != 4 {
        return false;
    }
    let mut horiz = [false; 4];
    for i in 0..4 {
        let p = pts[i];
        let q = pts[(i + 1) % 4];
        let dx = (q.x - p.x).abs();
        let dy = (q.y - p.y).abs();
        let is_h = dx > 1e-4 && dy <= 1e-4;
        let is_v = dy > 1e-4 && dx <= 1e-4;
        if !is_h && !is_v {
            return false;
        }
        horiz[i] = is_h;
    }
    horiz[0] != horiz[1] && horiz[1] != horiz[2] && horiz[2] != horiz[3] && horiz[3] != horiz[0]
}

fn is_convex_contour(pts: &[Pt]) -> bool {
    let mut clean: Vec<Pt> = Vec::with_capacity(pts.len());
    for &p in pts {
        if !p.0.is_finite() || !p.1.is_finite() {
            return false;
        }
        if let Some(&prev) = clean.last()
            && (p.0 - prev.0).hypot(p.1 - prev.1) <= 1e-6
        {
            continue;
        }
        clean.push(p);
    }
    while clean.len() > 1
        && let (Some(&first), Some(&last)) = (clean.first(), clean.last())
        && (last.0 - first.0).hypot(last.1 - first.1) <= 1e-6
    {
        clean.pop();
    }
    let n = clean.len();
    if n < 3 {
        return false;
    }
    let mut sign = 0.0f32;
    let mut total_turn = 0.0f64;
    for i in 0..n {
        let a = clean[i];
        let b = clean[(i + 1) % n];
        let c = clean[(i + 2) % n];
        let e1 = (b.0 - a.0, b.1 - a.1);
        let e2 = (c.0 - b.0, c.1 - b.1);
        let cross = e1.0 * e2.1 - e1.1 * e2.0;
        let dot = e1.0 * e2.0 + e1.1 * e2.1;
        if !cross.is_finite() || !dot.is_finite() {
            return false;
        }
        if cross.abs() <= 1e-6 {
            if dot < 0.0 {
                return false;
            }
            continue;
        }
        if sign == 0.0 {
            sign = cross.signum();
        } else if cross.signum() != sign {
            return false;
        }
        let turn = cross.atan2(dot);
        if !turn.is_finite() {
            return false;
        }
        total_turn += f64::from(turn);
    }
    sign != 0.0 && (total_turn.abs() - std::f64::consts::TAU).abs() <= 1e-2
}

fn contours_to_convex_polys(contours: &[Vec<Pt>]) -> Vec<Vec<Pos2>> {
    if contours.is_empty() {
        return Vec::new();
    }
    if contours.len() == 1 && is_convex_contour(&contours[0]) {
        let pts = &contours[0];
        let n = if pts.len() > 1 && pts.first() == pts.last() {
            pts.len() - 1
        } else {
            pts.len()
        };
        let poly: Vec<Pos2> = pts[..n].iter().map(|&(x, y)| pos2(x, y)).collect();
        return vec![poly];
    }
    let mesh = fill_contours(contours, Color32::WHITE, 0.0);
    mesh_to_triangles(&mesh)
}

fn complement_polys(contours: &[Vec<Pt>], bounds: Rect) -> Vec<Vec<Pos2>> {
    if !bounds.is_positive()
        || ![bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y]
            .iter()
            .all(|v| v.is_finite())
    {
        return Vec::new();
    }
    if contours.is_empty() {
        return vec![vec![
            pos2(bounds.min.x, bounds.min.y),
            pos2(bounds.max.x, bounds.min.y),
            pos2(bounds.max.x, bounds.max.y),
            pos2(bounds.min.x, bounds.max.y),
        ]];
    }
    // Expand the outer rectangle strictly past both `bounds` and every contour
    // vertex so contours crossing the canvas edge remain strictly interior holes
    // with zero edge crossings during triangulation.
    let mut min_x = bounds.min.x;
    let mut min_y = bounds.min.y;
    let mut max_x = bounds.max.x;
    let mut max_y = bounds.max.y;
    for contour in contours {
        for &(x, y) in contour {
            if x.is_finite() && y.is_finite() {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    let span = (max_x - min_x).abs().max((max_y - min_y).abs());
    let margin = (span * 1e-4).max(2.0);
    let (min_x, min_y, max_x, max_y) = (
        min_x - margin,
        min_y - margin,
        max_x + margin,
        max_y + margin,
    );
    if ![min_x, min_y, max_x, max_y].iter().all(|v| v.is_finite()) {
        return Vec::new();
    }
    let outer = vec![
        (min_x, min_y),
        (max_x, min_y),
        (max_x, max_y),
        (min_x, max_y),
    ];
    let mut all = Vec::with_capacity(contours.len() + 1);
    all.push(outer);
    all.extend(contours.iter().cloned());
    let mesh = fill_contours(&all, Color32::WHITE, 0.0);
    mesh_to_triangles(&mesh)
}

fn mesh_to_triangles(mesh: &Mesh) -> Vec<Vec<Pos2>> {
    let mut out = Vec::new();
    for tri in mesh.indices.as_chunks::<3>().0 {
        if out.len() >= MAX_MASK_POLYGONS {
            break;
        }
        let (Some(a), Some(b), Some(c)) = (
            mesh.vertices.get(tri[0] as usize),
            mesh.vertices.get(tri[1] as usize),
            mesh.vertices.get(tri[2] as usize),
        ) else {
            continue;
        };
        let twice =
            (b.pos.x - a.pos.x) * (c.pos.y - a.pos.y) - (b.pos.y - a.pos.y) * (c.pos.x - a.pos.x);
        if !twice.is_finite() || twice.abs() < 1e-6 {
            continue;
        }
        out.push(vec![a.pos, b.pos, c.pos]);
    }
    out
}

fn build_mask_region(
    prev: Option<&ClipRegion>,
    shape: &impl kurbo::Shape,
    affine: Affine,
    spec: &LottieMaskSpec,
    opacity: f32,
    bounds: Rect,
    pixels_per_point: f32,
) -> ClipRegion {
    if spec.mode == LottieMaskMode::None {
        return prev.cloned().unwrap_or_else(|| ClipRegion {
            polys: complement_polys(&[], bounds)
                .into_iter()
                .map(|p| (p, 1.0))
                .collect(),
        });
    }
    if !affine.is_finite() {
        return ClipRegion::default();
    }
    let tolerance = flatten_tolerance(affine, pixels_per_point);
    let raw_contours = flatten_shape(shape, affine, tolerance);
    let contours = non_zero_contours(&raw_contours);

    let (inside_polys, outside_polys) = if spec.inverted {
        let out = complement_polys(&contours, bounds);
        let ins = contours_to_convex_polys(&contours);
        (out, ins)
    } else {
        let ins = contours_to_convex_polys(&contours);
        let out = if spec.mode == LottieMaskMode::Subtract && prev.is_none() {
            complement_polys(&contours, bounds)
        } else {
            Vec::new()
        };
        (ins, out)
    };

    match prev {
        None => match spec.mode {
            LottieMaskMode::Add | LottieMaskMode::Intersect => {
                if opacity <= 1e-4 {
                    ClipRegion::default()
                } else {
                    ClipRegion {
                        polys: inside_polys
                            .into_iter()
                            .take(MAX_MASK_POLYGONS)
                            .map(|p| (p, opacity))
                            .collect(),
                    }
                }
            }
            LottieMaskMode::Subtract => {
                if opacity <= 1e-4 {
                    ClipRegion {
                        polys: complement_polys(&[], bounds)
                            .into_iter()
                            .map(|p| (p, 1.0))
                            .collect(),
                    }
                } else if opacity >= 1.0 - 1e-4 {
                    ClipRegion {
                        polys: outside_polys
                            .into_iter()
                            .take(MAX_MASK_POLYGONS)
                            .map(|p| (p, 1.0))
                            .collect(),
                    }
                } else {
                    let mut polys: Vec<(Vec<Pos2>, f32)> = outside_polys
                        .into_iter()
                        .take(MAX_MASK_POLYGONS)
                        .map(|p| (p, 1.0))
                        .collect();
                    let rem = MAX_MASK_POLYGONS.saturating_sub(polys.len());
                    polys.extend(
                        inside_polys
                            .into_iter()
                            .take(rem)
                            .map(|p| (p, 1.0 - opacity)),
                    );
                    ClipRegion { polys }
                }
            }
            LottieMaskMode::None => ClipRegion::default(),
        },
        Some(prev_region) => match spec.mode {
            LottieMaskMode::Intersect => {
                if opacity <= 1e-4 {
                    return ClipRegion::default();
                }
                let other = ClipRegion {
                    polys: inside_polys.into_iter().map(|p| (p, opacity)).collect(),
                };
                intersect_regions(prev_region, &other)
            }
            LottieMaskMode::Subtract => {
                if opacity <= 1e-4 {
                    return prev_region.clone();
                }
                let mut polys = prev_region.polys.clone();
                for cutter in &inside_polys {
                    polys = subtract_convex_from_region(polys, cutter, opacity);
                    if polys.len() >= MAX_MASK_POLYGONS {
                        polys.truncate(MAX_MASK_POLYGONS);
                        break;
                    }
                }
                ClipRegion { polys }
            }
            LottieMaskMode::Add => {
                if opacity <= 1e-4 {
                    return prev_region.clone();
                }
                let mut added: Vec<(Vec<Pos2>, f32)> =
                    inside_polys.into_iter().map(|p| (p, opacity)).collect();
                for (existing, _) in &prev_region.polys {
                    added = subtract_convex_from_region(added, existing, 1.0);
                    if added.is_empty() {
                        break;
                    }
                }
                let mut polys = prev_region.polys.clone();
                let rem = MAX_MASK_POLYGONS.saturating_sub(polys.len());
                polys.extend(added.into_iter().take(rem));
                ClipRegion { polys }
            }
            LottieMaskMode::None => prev_region.clone(),
        },
    }
}

fn build_track_matte_region(captured: &[Mesh], bounds: Rect, inverted: bool) -> ClipRegion {
    let mut matte_tris: Vec<(Vec<Pos2>, f32)> = Vec::new();
    for mesh in captured {
        for tri in mesh.indices.as_chunks::<3>().0 {
            if matte_tris.len() >= MAX_MASK_POLYGONS {
                break;
            }
            let (Some(a), Some(b), Some(c)) = (
                mesh.vertices.get(tri[0] as usize),
                mesh.vertices.get(tri[1] as usize),
                mesh.vertices.get(tri[2] as usize),
            ) else {
                continue;
            };
            let alpha =
                ((f32::from(a.color.a()) + f32::from(b.color.a()) + f32::from(c.color.a()))
                    / (3.0 * 255.0))
                    .clamp(0.0, 1.0);
            if alpha <= 1e-4 {
                continue;
            }
            let twice = (b.pos.x - a.pos.x) * (c.pos.y - a.pos.y)
                - (b.pos.y - a.pos.y) * (c.pos.x - a.pos.x);
            if !twice.is_finite() || twice.abs() < 1e-6 {
                continue;
            }
            let pts = if twice > 0.0 {
                vec![a.pos, b.pos, c.pos]
            } else {
                vec![a.pos, c.pos, b.pos]
            };
            matte_tris.push((pts, alpha));
        }
    }
    if !inverted {
        return ClipRegion { polys: matte_tris };
    }
    if !bounds.is_positive()
        || ![bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y]
            .iter()
            .all(|v| v.is_finite())
    {
        return ClipRegion::default();
    }
    let boundary = triangles_boundary_contours(&matte_tris);
    let mut polys: Vec<(Vec<Pos2>, f32)> = complement_polys(&boundary, bounds)
        .into_iter()
        .map(|p| (p, 1.0))
        .collect();
    for (tri, alpha) in matte_tris {
        if polys.len() >= MAX_MASK_POLYGONS {
            break;
        }
        if alpha < 1.0 - 1e-4 {
            polys.push((tri, (1.0 - alpha).clamp(0.0, 1.0)));
        }
    }
    ClipRegion { polys }
}

fn triangles_boundary_contours(tris: &[(Vec<Pos2>, f32)]) -> Vec<Vec<Pt>> {
    type Key = (i64, i64);
    let key = |p: Pos2| -> Key { ((p.x * 100.0).round() as i64, (p.y * 100.0).round() as i64) };
    let mut directed: HashMap<(Key, Key), (Pos2, Pos2)> = HashMap::new();
    for (tri, _) in tris {
        if tri.len() < 3 {
            continue;
        }
        for i in 0..3 {
            let a = tri[i];
            let b = tri[(i + 1) % 3];
            let ka = key(a);
            let kb = key(b);
            if ka == kb {
                continue;
            }
            if directed.remove(&(kb, ka)).is_none() {
                directed.insert((ka, kb), (a, b));
            }
        }
    }
    let mut next_map: HashMap<Key, Vec<(Key, Pos2)>> = HashMap::new();
    for ((ka, kb), (_, b)) in directed {
        next_map.entry(ka).or_default().push((kb, b));
    }
    let mut contours = Vec::new();
    while let Some((&start, _)) = next_map.iter().next() {
        let mut contour: Vec<Pt> = Vec::new();
        let mut cur = start;
        for _ in 0..MAX_FLATTEN_POINTS {
            let next_opt = if let Some(list) = next_map.get_mut(&cur) {
                let item = list.pop();
                if list.is_empty() {
                    next_map.remove(&cur);
                }
                item
            } else {
                None
            };
            let Some((nxt, pos)) = next_opt else {
                break;
            };
            contour.push((pos.x, pos.y));
            cur = nxt;
            if cur == start {
                break;
            }
        }
        if contour.len() >= 3 {
            contours.push(contour);
        }
    }
    contours
}

fn intersect_regions(a: &ClipRegion, b: &ClipRegion) -> ClipRegion {
    let mut out = Vec::new();
    for (pa, aa) in &a.polys {
        let ba = Rect::from_points(pa);
        for (pb, ab) in &b.polys {
            if out.len() >= MAX_MASK_POLYGONS {
                return ClipRegion { polys: out };
            }
            let bb = Rect::from_points(pb);
            if !ba.intersects(bb) {
                continue;
            }
            let inter = crate::mesh_post::intersect_convex(pa, pb);
            let alpha = (*aa * *ab).clamp(0.0, 1.0);
            if inter.len() >= 3 && alpha > 1e-4 {
                out.push((inter, alpha));
            }
        }
    }
    ClipRegion { polys: out }
}

fn subtract_convex_from_region(
    region: Vec<(Vec<Pos2>, f32)>,
    cutter: &[Pos2],
    cut_alpha: f32,
) -> Vec<(Vec<Pos2>, f32)> {
    if cutter.len() < 3 || cut_alpha <= 1e-4 {
        return region;
    }
    let mut twice = 0.0f32;
    for i in 0..cutter.len() {
        let p = cutter[i];
        let q = cutter[(i + 1) % cutter.len()];
        twice += p.x * q.y - q.x * p.y;
    }
    if !twice.is_finite() || twice.abs() < 1e-6 {
        return region;
    }
    let sign = twice.signum();
    let cutter_bounds = Rect::from_points(cutter);
    let mut out = Vec::with_capacity(region.len());
    for (poly, poly_alpha) in region {
        if out.len() >= MAX_MASK_POLYGONS {
            out.push((poly, poly_alpha));
            continue;
        }
        let poly_bounds = Rect::from_points(&poly);
        if !poly_bounds.intersects(cutter_bounds) {
            out.push((poly, poly_alpha));
            continue;
        }
        let mut rem = poly;
        for i in 0..cutter.len() {
            let a = cutter[i];
            let b = cutter[(i + 1) % cutter.len()];
            let outside = clip_poly_halfplane(&rem, a, b, sign, true);
            if outside.len() >= 3 {
                out.push((outside, poly_alpha));
            }
            rem = clip_poly_halfplane(&rem, a, b, sign, false);
            if rem.len() < 3 {
                break;
            }
        }
        if rem.len() >= 3 && cut_alpha < 1.0 - 1e-4 {
            let rem_alpha = (poly_alpha * (1.0 - cut_alpha)).clamp(0.0, 1.0);
            if rem_alpha > 1e-4 {
                out.push((rem, rem_alpha));
            }
        }
    }
    out.truncate(MAX_MASK_POLYGONS);
    out
}

fn clip_poly_halfplane(
    poly: &[Pos2],
    a: Pos2,
    b: Pos2,
    sign: f32,
    keep_outside: bool,
) -> Vec<Pos2> {
    if poly.len() < 3 {
        return Vec::new();
    }
    let side = |p: Pos2| -> f32 {
        let cross = ((b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)) * sign;
        if keep_outside { -cross } else { cross }
    };
    let mut out = Vec::with_capacity(poly.len() + 2);
    let mut prev = poly[poly.len() - 1];
    let mut prev_d = side(prev);
    for &cur in poly {
        let d = side(cur);
        if d >= 0.0 {
            if prev_d < 0.0 {
                let denom = prev_d - d;
                let k = if denom.abs() > 1e-12 {
                    (prev_d / denom).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                out.push(pos2(
                    prev.x + (cur.x - prev.x) * k,
                    prev.y + (cur.y - prev.y) * k,
                ));
            }
            out.push(cur);
        } else if prev_d >= 0.0 {
            let denom = prev_d - d;
            let k = if denom.abs() > 1e-12 {
                (prev_d / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            out.push(pos2(
                prev.x + (cur.x - prev.x) * k,
                prev.y + (cur.y - prev.y) * k,
            ));
        }
        prev = cur;
        prev_d = d;
    }
    if out.len() >= 3 { out } else { Vec::new() }
}

fn clip_mesh_with_region(mesh: &Mesh, region: &ClipRegion) -> Vec<Mesh> {
    if region.polys.is_empty() || mesh.indices.len() < 3 {
        return Vec::new();
    }
    let all_opaque = region
        .polys
        .iter()
        .all(|(_, alpha)| (*alpha - 1.0).abs() <= 1e-4);
    if all_opaque {
        let polys: Vec<Vec<Pos2>> = region.polys.iter().map(|(p, _)| p.clone()).collect();
        let clipped = crate::mesh_post::clip_mesh(mesh, &polys);
        return if clipped.indices.len() >= 3 {
            vec![clipped]
        } else {
            Vec::new()
        };
    }
    let mut out = Vec::new();
    for (poly, alpha) in &region.polys {
        if *alpha <= 1e-4 {
            continue;
        }
        let mut clipped = crate::mesh_post::clip_mesh(mesh, std::slice::from_ref(poly));
        if clipped.indices.len() >= 3 {
            if (*alpha - 1.0).abs() > 1e-4 {
                for v in &mut clipped.vertices {
                    v.color = v.color.linear_multiply(*alpha);
                }
            }
            out.push(clipped);
        }
    }
    out
}

// ---------------------------------------------------------------- .lottie archives

mod dotlottie {
    use std::io::{Cursor, Read};

    use super::MAX_LOTTIE_BYTES;

    /// Most entries a `.lottie` archive may list before it is refused.
    const MAX_ENTRIES: usize = 512;

    /// The animation JSON inside a `.lottie` archive: the manifest's
    /// `activeAnimationId` (or its first animation) when it names one that
    /// exists, otherwise the first `animations/*.json` entry. Sizes are checked
    /// against [`MAX_LOTTIE_BYTES`] before and while reading, so a zip bomb stops
    /// at the cap.
    pub fn read_lottie_animation(bytes: &[u8]) -> Result<Vec<u8>, String> {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
            .map_err(|_| "not a readable .lottie archive".to_string())?;
        if archive.len() > MAX_ENTRIES {
            return Err(format!(
                "the .lottie archive lists too many files (max {MAX_ENTRIES})"
            ));
        }
        let names: Vec<String> = archive
            .file_names()
            .filter_map(Result::ok)
            .map(|name| name.into_owned())
            .collect();
        let animations: Vec<&String> = names
            .iter()
            .filter(|name| {
                name.starts_with("animations/")
                    && name.to_ascii_lowercase().ends_with(".json")
                    && !name.ends_with('/')
            })
            .collect();
        let preferred = manifest_choice(&mut archive)
            .map(|id| format!("animations/{id}.json"))
            .filter(|path| animations.contains(&path));
        let chosen = preferred
            .or_else(|| animations.first().map(|name| (*name).clone()))
            .ok_or_else(|| "the .lottie archive has no animations/*.json entry".to_string())?;
        read_entry(&mut archive, &chosen)
    }

    fn manifest_choice(archive: &mut zip::ZipArchive<Cursor<&[u8]>>) -> Option<String> {
        let text = read_entry(archive, "manifest.json").ok()?;
        let manifest: serde_json::Value = serde_json::from_slice(&text).ok()?;
        let id = manifest
            .get("activeAnimationId")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
            .or_else(|| {
                manifest
                    .get("animations")?
                    .as_array()?
                    .first()?
                    .get("id")?
                    .as_str()
                    .map(str::to_owned)
            })?;
        let safe = !id.is_empty()
            && id.len() <= 128
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            && !id.contains("..");
        safe.then_some(id)
    }

    fn read_entry(
        archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
        name: &str,
    ) -> Result<Vec<u8>, String> {
        let entry = archive
            .by_name(name)
            .map_err(|_| format!("the .lottie archive can't read {name}"))?;
        if entry.size() > MAX_LOTTIE_BYTES as u64 {
            return Err(format!(
                "animation is too large ({} bytes, max {MAX_LOTTIE_BYTES})",
                entry.size()
            ));
        }
        let mut out = Vec::new();
        entry
            .take(MAX_LOTTIE_BYTES as u64 + 1)
            .read_to_end(&mut out)
            .map_err(|_| format!("the .lottie archive can't read {name}"))?;
        if out.len() > MAX_LOTTIE_BYTES {
            return Err(format!(
                "animation is too large (max {MAX_LOTTIE_BYTES} bytes)"
            ));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 30-frame, 100x100 animation: a red 20x20 rectangle moving from
    /// x=20 to x=80 across the composition.
    fn tiny_json() -> String {
        r#"{
          "v":"5.5.7","fr":30,"ip":0,"op":30,"w":100,"h":100,"nm":"tiny","ddd":0,
          "assets":[],
          "layers":[{
            "ddd":0,"ind":1,"ty":4,"nm":"Rect","sr":1,
            "ks":{
              "a":{"a":0,"k":[0,0]},
              "p":{"a":1,"k":[
                {"t":0,"s":[20,50],"e":[80,50],
                 "i":{"x":[0.5],"y":[0.5]},"o":{"x":[0.5],"y":[0.5]}},
                {"t":30,"s":[80,50]}
              ]},
              "s":{"a":0,"k":[100,100]},
              "r":{"a":0,"k":0},
              "o":{"a":0,"k":100}
            },
            "ao":0,
            "shapes":[{"ty":"gr","it":[
              {"ty":"rc","d":1,"s":{"a":0,"k":[20,20]},
               "p":{"a":0,"k":[0,0]},"r":{"a":0,"k":0}},
              {"ty":"fl","c":{"a":0,"k":[1,0,0,1]},"o":{"a":0,"k":100},"r":1},
              {"ty":"tr","p":{"a":0,"k":[0,0]},"a":{"a":0,"k":[0,0]},
               "s":{"a":0,"k":[100,100]},"r":{"a":0,"k":0},"o":{"a":0,"k":100}}
            ]}],
            "ip":0,"op":30,"st":0,"bm":0
          }]
        }"#
        .to_string()
    }

    fn stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        use std::io::Write;
        let mut buffer = std::io::Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut buffer);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            for (name, data) in entries {
                writer.start_file(*name, options).expect("entry");
                writer.write_all(data).expect("write entry");
            }
            writer.finish().expect("finish");
        }
        buffer.into_inner()
    }

    #[test]
    fn parses_a_tiny_animation() {
        let composition = parse_composition(tiny_json().as_bytes()).expect("valid tiny Lottie");
        let info = info_of(&composition).expect("info");
        assert_eq!((info.width, info.height), (100, 100));
        assert_eq!(info.frame_rate, 30.0);
        assert_eq!(info.duration_ms, 1000);
        assert_eq!(info.start_frame, 0.0);
        assert_eq!(info.end_frame, 30.0);
    }

    #[test]
    fn reads_a_lottie_zip_with_a_manifest() {
        let json = tiny_json();
        let manifest = br#"{"version":"1.0","activeAnimationId":"tiny",
            "animations":[{"id":"tiny","path":"animations/tiny.json"}]}"#;
        let archive = stored_zip(&[
            ("manifest.json", manifest.as_slice()),
            ("animations/tiny.json", json.as_bytes()),
        ]);
        let composition = parse_composition(&archive).expect("valid .lottie");
        assert_eq!(info_of(&composition).map(|i| i.duration_ms), Some(1000));
    }

    #[test]
    fn reads_a_compressed_lottie_and_follows_the_active_animation() {
        use std::io::Write;
        let mut buffer = std::io::Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut buffer);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            writer
                .start_file("manifest.json", options)
                .expect("manifest");
            writer
                .write_all(br#"{"activeAnimationId":"second","animations":[{"id":"first"},{"id":"second"}]}"#)
                .expect("write manifest");
            writer
                .start_file("animations/first.json", options)
                .expect("first");
            writer.write_all(b"not json").expect("write first");
            writer
                .start_file("animations/second.json", options)
                .expect("second");
            writer
                .write_all(tiny_json().as_bytes())
                .expect("write second");
            writer.finish().expect("finish");
        }
        let composition = parse_composition(buffer.get_ref()).expect("valid compressed .lottie");
        assert_eq!(info_of(&composition).map(|i| i.duration_ms), Some(1000));
    }

    #[test]
    fn limits_reject_hostile_input_without_panicking() {
        assert!(parse_composition(&vec![0u8; MAX_LOTTIE_BYTES + 1]).is_err());
        assert!(parse_composition(b"not a zip and not json").is_err());
        assert!(parse_composition(b"PK\x03\x04garbage").is_err());
        let deep = format!(
            "{}{}",
            "[".repeat(MAX_JSON_DEPTH + 1),
            "]".repeat(MAX_JSON_DEPTH + 1)
        );
        assert!(parse_composition(deep.as_bytes()).is_err());
        let empty_archive = stored_zip(&[("manifest.json", b"{}")]);
        assert!(parse_composition(&empty_archive).is_err());
    }

    const KS: &str = r#""ks":{"a":{"a":0,"k":[0,0]},"p":{"a":0,"k":[0,0]},"s":{"a":0,"k":[100,100]},"r":{"a":0,"k":0},"o":{"a":0,"k":100}}"#;

    fn wrap(assets: &str, layers: &str) -> String {
        format!(
            r#"{{"v":"5.5.7","fr":30,"ip":0,"op":30,"w":100,"h":100,"nm":"x","ddd":0,"assets":[{assets}],"layers":[{layers}]}}"#
        )
    }

    fn instance(ind: usize, target: &str) -> String {
        format!(
            r#"{{"ddd":0,"ind":{ind},"ty":0,"nm":"i","refId":"{target}","w":100,"h":100,{KS},"ao":0,"ip":0,"op":30,"st":0,"bm":0}}"#
        )
    }

    /// N79: a diamond of precompositions has no cycle but expands to 2^levels.
    #[test]
    fn diamond_precompositions_are_refused_by_the_work_budget() {
        let levels = 25;
        let mut assets = Vec::new();
        for level in 0..levels {
            let next = format!("c{}", level + 1);
            assets.push(format!(
                r#"{{"id":"c{level}","layers":[{},{}]}}"#,
                instance(1, &next),
                instance(2, &next)
            ));
        }
        assets.push(format!(r#"{{"id":"c{levels}","layers":[]}}"#));
        let json = wrap(&assets.join(","), &instance(1, "c0"));
        let started = std::time::Instant::now();
        let err = parse_composition(json.as_bytes()).expect_err("diamond must be refused");
        assert!(err.contains("per frame"), "{err}");
        // Hang guard only (measured near-instant here): the refusal above
        // is what proves the work budget stops the expansion.
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
    }

    /// N79: repeaters in one group multiply, so four of 256 copies is 256^4.
    #[test]
    fn stacked_repeaters_are_refused_by_the_work_budget() {
        let rp = r#"{"ty":"rp","c":{"a":0,"k":256},"o":{"a":0,"k":0},"m":1,"tr":{"p":{"a":0,"k":[1,0]},"a":{"a":0,"k":[0,0]},"s":{"a":0,"k":[100,100]},"r":{"a":0,"k":0},"so":{"a":0,"k":100},"eo":{"a":0,"k":100}}}"#;
        let layer = format!(
            r#"{{"ddd":0,"ind":1,"ty":4,"nm":"r","sr":1,{KS},"ao":0,"shapes":[{{"ty":"gr","it":[
              {{"ty":"rc","d":1,"s":{{"a":0,"k":[2,2]}},"p":{{"a":0,"k":[0,0]}},"r":{{"a":0,"k":0}}}},
              {{"ty":"fl","c":{{"a":0,"k":[1,0,0,1]}},"o":{{"a":0,"k":100}},"r":1}},
              {rp},{rp},{rp},{rp},
              {{"ty":"tr","p":{{"a":0,"k":[0,0]}},"a":{{"a":0,"k":[0,0]}},"s":{{"a":0,"k":[100,100]}},"r":{{"a":0,"k":0}},"o":{{"a":0,"k":100}}}}
            ]}}],"ip":0,"op":30,"st":0,"bm":0}}"#
        );
        let json = wrap("", &layer);
        let err = parse_composition(json.as_bytes()).expect_err("must be refused");
        assert!(err.contains("per frame"), "{err}");
    }

    #[test]
    fn a_plain_nested_precomposition_still_loads() {
        let assets = format!(
            r#"{{"id":"a","layers":[{}]}},{{"id":"b","layers":[]}}"#,
            instance(1, "b")
        );
        let json = wrap(&assets, &instance(1, "a"));
        parse_composition(json.as_bytes()).expect("ordinary nesting loads");
    }

    #[test]
    fn frame_selection_loops_or_holds_the_last_frame() {
        let composition = parse_composition(tiny_json().as_bytes()).expect("valid Lottie");
        let info = info_of(&composition).expect("info");
        assert!((frame_at(&info, 0, 1.0, true) - 0.0).abs() < 1e-6);
        assert!((frame_at(&info, 500, 1.0, true) - 15.0).abs() < 1e-6);
        // Twice the speed covers the whole animation in half a second, so the
        // loop wraps back to frame 0.
        assert!(frame_at(&info, 500, 2.0, true) < 1e-3);
        // At exactly one second a loop is back at frame 0, while a non-looping
        // animation holds the last drawable frame.
        assert!(frame_at(&info, 1000, 1.0, true) < 1e-3);
        let held = frame_at(&info, 1000, 1.0, false);
        assert!(held > 29.9 && held < 30.0);
    }

    #[test]
    fn m90_t2_render_composition_cached_clamps_frame_below_exclusive_end() {
        // 1-frame-per-second animation (ip=0, op=1): at elapsed=3999ms, speed=0.25,
        // looping gives frame=0.99975, which quantizes to 1000 milliframes == op.
        // Without clamping below `end_frame`, velato renders a blank frame.
        let one_frame_json = tiny_json()
            .replace(r#""fr":30,"ip":0,"op":30"#, r#""fr":1,"ip":0,"op":1"#)
            .replace(r#""ip":0,"op":30,"st":0"#, r#""ip":0,"op":1,"st":0"#);
        let composition = parse_composition(one_frame_json.as_bytes()).expect("valid Lottie");
        let info = info_of(&composition).expect("info");
        let frame = frame_at(&info, 3999, 0.25, true);
        assert!(frame < info.end_frame && frame > info.end_frame - 0.0005);
        let key = frame_cache_key(frame, 100.0, 100.0, 1.0, 1.0);
        assert_eq!(key.frame_milliframes, 1000);
        let cached =
            render_composition_cached(&composition, &info, egui::vec2(100.0, 100.0), key, 1.0, 1.0);
        assert!(
            !cached.shapes.is_empty(),
            "quantized frame near exclusive end_frame must still draw visible shapes"
        );
    }
}
