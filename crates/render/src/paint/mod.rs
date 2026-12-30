//! Slide painting using [`egui::Painter`].

mod backdrop;
#[cfg(test)]
pub(crate) use backdrop::backdrop_work;
mod charts_tables;
mod controls;
pub(crate) use controls::{box_ink, question_row_colors, readable};
mod effects;
mod frames;
mod inner_shadow;
mod picture_fx;
mod shapes;
mod three_d;

pub use charts_tables::{AxisScale, compute_axis_scale};
pub(crate) use charts_tables::{cell_text_rect, fraction_rect, table_owner_grid};
pub use controls::{MarkerCardLayout, fill_marker_card_rects, layout_marker_card};
pub use controls::{
    dial_point, progress_bar_fill_rect, progress_ring_point, slider_fill_rect,
    slider_handle_radius, slider_thumb_center, slider_track_rect, value_fraction,
};
pub(crate) use controls::{marker_dot_bounds, slider_thumb_radius};
pub(crate) use picture_fx::{MAX_OUTLINE_EDGES, edge_key, pos_key};
#[cfg(test)]
pub(crate) use shapes::shape_mesh_cache_limit;
pub use shapes::{
    DEFAULT_SHAPE_MESH_CACHE_MAX, clear_shape_mesh_cache, ellipse_segment_count, image_dest_rect,
    paint_hotspot_shape, paint_outline, paint_shape, picture_uv_window, set_shape_mesh_cache_limit,
};

use coursecraft_course::{Align, Color, ShapeKind, Theme, VAlign};
use egui::epaint::PathShape;
use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};

use crate::compose::{DrawItem, Hit, ResolvedFill, ResolvedOutline, ResolvedTextRun, Visual};
use crate::layout::SlideTransform;
use crate::media::{MediaCache, MediaFetch, MediaSource, MediaView};
use crate::shape_geometry::shape_text_rect;

use charts_tables::{
    draw_draw_card, draw_image_placeholder, draw_web_placeholder, paint_chart, paint_table,
};
use controls::{
    paint_answer_visual, paint_drag_mark, paint_input_visual, paint_marker_card, paint_marker_dot,
    paint_progress_meter, paint_review_mark, paint_review_outline, paint_scroll_panel, paint_timer,
};
use effects::{
    active_max_effect_layers, effect_copies, expand_clamped, outer_shadows, paint_shape_effect,
    paint_shape_outline_effect, paint_text_effect,
};
use inner_shadow::{InnerShadows, paint_inner_shadows};
pub(crate) use shapes::image_target_px;
use shapes::{
    paint_gradient_fill, paint_path, paint_path_silhouette, paint_picture_fill, paint_shape_fx,
};

const DIM_FACTOR: f32 = 0.35;
pub const DEFAULT_BACKGROUND_COLOR: egui::Color32 = egui::Color32::WHITE;

/// UV window of the whole texture: no crop.
pub const FULL_UV: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

/// Presentational highlight state for hover and press.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Highlight {
    pub hovered: Option<Hit>,
    pub pressed: Option<Hit>,
}

pub(super) fn apply_dim(color: Color32, dimmed: bool, opacity: f32) -> Color32 {
    let mut c = if dimmed {
        color.gamma_multiply(DIM_FACTOR)
    } else {
        color
    };
    if opacity < 1.0 {
        c = c.gamma_multiply(opacity.clamp(0.0, 1.0));
    }
    c
}

/// An outline faded with its object: its colour, and every stop of its gradient.
fn dimmed_outline(outline: &ResolvedOutline, dimmed: bool, opacity: f32) -> ResolvedOutline {
    let mut out = outline.clone();
    out.color = apply_dim(outline.color, dimmed, opacity);
    if let Some(ResolvedFill::Linear { stops, .. } | ResolvedFill::Radial { stops, .. }) =
        &mut out.gradient
    {
        for stop in stops {
            stop.color = apply_dim(stop.color, dimmed, opacity);
        }
    }
    out
}

/// Button fill geometry: a rounded rectangle matching the old 6 px radius.
fn button_shape(rect: Rect, scale: f32) -> (ShapeKind, Vec<f32>) {
    let radius = (6.0 * scale).clamp(0.0, 255.0);
    let shortest = rect.width().min(rect.height()).max(1e-3);
    (
        ShapeKind::RoundedRectangle,
        vec![(radius / shortest).clamp(0.0, 0.5)],
    )
}

fn lighten_color(color: Color32, amount: f32) -> Color32 {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    let r = (r as f32 + (255.0 - r as f32) * amount)
        .clamp(0.0, 255.0)
        .round() as u8;
    let g = (g as f32 + (255.0 - g as f32) * amount)
        .clamp(0.0, 255.0)
        .round() as u8;
    let b = (b as f32 + (255.0 - b as f32) * amount)
        .clamp(0.0, 255.0)
        .round() as u8;
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn darken_color(color: Color32, amount: f32) -> Color32 {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    let r = (r as f32 * (1.0 - amount)).clamp(0.0, 255.0).round() as u8;
    let g = (g as f32 * (1.0 - amount)).clamp(0.0, 255.0).round() as u8;
    let b = (b as f32 * (1.0 - amount)).clamp(0.0, 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// Resolves `(effective_fill, solid_override)` for interactive button/shape fills.
///
/// While pressed, `down` wins if it defines a fill of its own (`down_fill` or
/// `down_has_fill_style`); otherwise a solid `hover_fill` keeps showing while hovered.
#[allow(clippy::too_many_arguments)]
fn resolve_pointer_fill(
    base_fill: Color32,
    hover_fill: Option<Color32>,
    down_fill: Option<Color32>,
    down_has_fill_style: bool,
    disabled: bool,
    is_hovered: bool,
    is_pressed: bool,
    auto_hover_darken: bool,
) -> (Color32, bool) {
    if disabled {
        return (base_fill, false);
    }
    if is_pressed {
        let solid_override =
            down_fill.is_some() || (!down_has_fill_style && is_hovered && hover_fill.is_some());
        let effective = if down_has_fill_style {
            base_fill
        } else {
            down_fill
                .or(if is_hovered { hover_fill } else { None })
                .unwrap_or_else(|| {
                    if auto_hover_darken {
                        darken_color(base_fill, 0.15)
                    } else {
                        base_fill
                    }
                })
        };
        return (effective, solid_override);
    }
    if is_hovered {
        let effective = hover_fill.unwrap_or_else(|| {
            if auto_hover_darken {
                lighten_color(base_fill, 0.12)
            } else {
                base_fill
            }
        });
        return (effective, hover_fill.is_some());
    }
    (base_fill, false)
}

#[allow(clippy::too_many_arguments)]
fn paint_text_with_options(
    slide_painter: &Painter,
    screen_rect: Rect,
    scale: f32,
    runs: &[ResolvedTextRun],
    paragraphs: &[coursecraft_course::Paragraph],
    align: &Align,
    valign: &VAlign,
    autofit: coursecraft_course::Autofit,
    wrap: bool,
    insets: Option<coursecraft_course::TextInsets>,
    direction: coursecraft_course::TextDirection,
    columns: u8,
    column_gap: f32,
    dimmed: bool,
    opacity: f32,
    theme_text_color: Color32,
) {
    let Some((text_rect, layout_rect, rot_deg)) =
        crate::text_layout::text_box_layout(screen_rect, scale, insets, direction)
    else {
        return;
    };
    let dir_marker = (rot_deg != 0.0).then(|| slide_painter.add(egui::Shape::Noop));
    let dimmed_runs: Option<Vec<ResolvedTextRun>> = if dimmed || opacity < 1.0 {
        Some(
            runs.iter()
                .map(|run| ResolvedTextRun {
                    color: apply_dim(run.color, dimmed, opacity),
                    highlight: run.highlight.map(|c| apply_dim(c, dimmed, opacity)),
                    underline_color: run.underline_color.map(|c| apply_dim(c, dimmed, opacity)),
                    ..run.clone()
                })
                .collect(),
        )
    } else {
        None
    };
    let effective_runs = dimmed_runs.as_deref().unwrap_or(runs);
    let laid = crate::stacked_text::layout_directed(
        slide_painter.ctx(),
        layout_rect,
        scale,
        effective_runs,
        paragraphs,
        *align,
        *valign,
        autofit,
        wrap,
        (columns, column_gap),
        direction,
    );
    let fallback_color = apply_dim(theme_text_color, dimmed, opacity);
    for paragraph in &laid.paragraphs {
        crate::text_layout::paint_paragraph_backdrop(slide_painter, paragraph);
        slide_painter.galley(paragraph.pos, paragraph.galley.clone(), fallback_color);
        crate::text_layout::paint_underlines(slide_painter, paragraph, paragraph.pos);
        if let Some(marker) = &paragraph.marker {
            crate::text_layout::paint_marker(slide_painter, marker, fallback_color);
        }
    }
    if let Some(marker) = dir_marker {
        transform_painted_shapes(
            slide_painter,
            marker,
            &crate::mesh_post::MeshPost::turn(text_rect.center(), rot_deg, false, false),
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_text(
    slide_painter: &Painter,
    screen_rect: Rect,
    scale: f32,
    runs: &[ResolvedTextRun],
    paragraphs: &[coursecraft_course::Paragraph],
    align: &Align,
    valign: &VAlign,
    autofit: coursecraft_course::Autofit,
    dimmed: bool,
    opacity: f32,
    theme_text_color: Color32,
) {
    paint_text_with_options(
        slide_painter,
        screen_rect,
        scale,
        runs,
        paragraphs,
        align,
        valign,
        autofit,
        true,
        None,
        coursecraft_course::TextDirection::Horizontal,
        1,
        coursecraft_course::DEFAULT_COLUMN_GAP,
        dimmed,
        opacity,
        theme_text_color,
    );
}

/// Paint the slide background through a [`SlideTransform`], optionally shifted by `offset`.
pub fn paint_background(
    painter: &Painter,
    t: &SlideTransform,
    theme: Option<&Theme>,
    slide_bg: Option<&Color>,
    offset: (f32, f32),
) {
    let bg_color = slide_bg
        .and_then(crate::color::parse_color)
        .or_else(|| theme.and_then(|th| crate::color::parse_color(&th.background)))
        .unwrap_or(DEFAULT_BACKGROUND_COLOR);

    let slide_rect = t.slide_rect();
    if offset == (0.0, 0.0) {
        painter.rect_filled(slide_rect, CornerRadius::ZERO, bg_color);
    } else {
        let scale = t.scale();
        let shifted = Rect::from_min_size(
            pos2(
                slide_rect.min.x + offset.0 * scale,
                slide_rect.min.y + offset.1 * scale,
            ),
            slide_rect.size(),
        );
        let clipped = shifted.intersect(slide_rect);
        if clipped.is_positive() {
            painter.rect_filled(clipped, CornerRadius::ZERO, bg_color);
        }
    }
}

/// Axis-aligned screen bounds of a rotated and flipped rectangle.
fn transformed_bounds(rect: Rect, rotation: f32, flip_h: bool, flip_v: bool) -> Rect {
    let centre = rect.center();
    let corners = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ];
    let mut min = pos2(f32::INFINITY, f32::INFINITY);
    let mut max = pos2(f32::NEG_INFINITY, f32::NEG_INFINITY);
    for corner in corners {
        let corner = crate::compose::flip_point(
            crate::compose::rotate_point(corner, centre, rotation),
            centre,
            flip_h,
            flip_v,
        );
        min.x = min.x.min(corner.x);
        min.y = min.y.min(corner.y);
        max.x = max.x.max(corner.x);
        max.y = max.y.max(corner.y);
    }
    Rect::from_min_max(min, max)
}

/// Tessellate every shape painted after `marker`, run the meshes through `post` (scale,
/// rotate, mirror, mask, tint), and replace the originals with the results.
///
/// Text and images become textured meshes here too, so they change exactly like shapes.
pub(crate) fn transform_painted_shapes(
    painter: &Painter,
    marker: egui::layers::ShapeIdx,
    post: &crate::mesh_post::MeshPost<'_>,
) {
    let mut painted: Vec<(egui::layers::ShapeIdx, egui::epaint::ClippedShape)> = Vec::new();
    // `for_each_shape` does not expose the index, but entries are in order.
    let mut index = 0usize;
    painter.for_each_shape(|shape| {
        if index > marker.0 {
            painted.push((egui::layers::ShapeIdx(index), shape.clone()));
        }
        index = index.saturating_add(1);
    });
    if painted.is_empty() {
        return;
    }
    for (idx, _) in &painted {
        painter.set(*idx, egui::Shape::Noop);
    }
    painter.set(marker, egui::Shape::Noop);

    let ppp = painter.pixels_per_point();
    let outer_clip = painter.clip_rect();
    let moves_geometry = post.scales()
        || post.offset != egui::Vec2::ZERO
        || (post.rotation.is_finite() && post.rotation != 0.0);
    for (_, mut clipped) in painted {
        let orig_clip = clipped.clip_rect;
        let inner_clip = orig_clip != outer_clip
            && orig_clip.min.x.is_finite()
            && orig_clip.min.y.is_finite()
            && orig_clip.max.x.is_finite()
            && orig_clip.max.y.is_finite();
        if inner_clip && !orig_clip.is_positive() {
            continue;
        }
        if !inner_clip && moves_geometry {
            // Content is laid out larger or smaller (or shifted/turned) than it shows;
            // don't let tessellation cull parts that the transform brings back on screen.
            // The painter clips the result.
            clipped.clip_rect = Rect::EVERYTHING;
        }
        let clip_quad = inner_clip.then(|| {
            vec![
                orig_clip.left_top(),
                orig_clip.right_top(),
                orig_clip.right_bottom(),
                orig_clip.left_bottom(),
            ]
        });
        for primitive in painter.ctx().tessellate(vec![clipped], ppp).into_iter() {
            let egui::epaint::Primitive::Mesh(mut mesh) = primitive.primitive else {
                continue;
            };
            if let Some(quad) = clip_quad.as_ref() {
                mesh = crate::mesh_post::clip_mesh(&mesh, std::slice::from_ref(quad));
                if mesh.is_empty() {
                    continue;
                }
            }
            let mesh = post.apply(mesh, ppp);
            if !mesh.is_empty() {
                painter.add(egui::Shape::mesh(mesh));
            }
        }
    }
}

/// Screen-space margin a shadow or glow can paint beyond the item frame.
fn effect_margin(item: &DrawItem, scale: f32) -> f32 {
    let shadow = item.shadow.as_ref().map_or(0.0, |shadow| {
        shadow
            .layers()
            .filter(|layer| !layer.inner)
            .map(|layer| layer.offset_x.abs().max(layer.offset_y.abs()) + layer.blur)
            .fold(0.0_f32, f32::max)
            * scale
    });
    let glow = item
        .glow
        .as_ref()
        .map_or(0.0, |glow| glow.size.max(0.0) * scale);
    let reflection = match &item.visual {
        Visual::Image {
            reflection: Some(r),
            ..
        }
        | Visual::Shape {
            fx:
                crate::compose::ObjectFx {
                    reflection: Some(r),
                    ..
                },
            ..
        }
        | Visual::Button {
            fx:
                crate::compose::ObjectFx {
                    reflection: Some(r),
                    ..
                },
            ..
        } => (r.gap + r.size * item.rect.height()).max(0.0) * scale,
        _ => 0.0,
    };
    let frame = match &item.visual {
        Visual::Image { frame: Some(f), .. } => {
            crate::frame_layout::frame_overhang(item.rect, f.thickness) * scale
        }
        _ => 0.0,
    };
    let three_d = match &item.visual {
        Visual::Image {
            effect_3d: Some(e), ..
        }
        | Visual::Shape {
            fx: crate::compose::ObjectFx {
                effect_3d: Some(e), ..
            },
            ..
        }
        | Visual::Button {
            fx: crate::compose::ObjectFx {
                effect_3d: Some(e), ..
            },
            ..
        } => {
            let extent = item.rect.width().max(item.rect.height()).max(0.0);
            let tilted = e.rot_x != 0.0 || e.rot_y != 0.0;
            let mut reach = if tilted { 0.65 * extent } else { 0.0 } + e.depth;
            if tilted && e.perspective > 0.0 {
                // Perspective enlarges what comes toward the viewer, by up to 5x
                // (the projection never divides by less than a fifth of the focal distance).
                let focal = extent * (150.0 / e.perspective);
                let near = 0.5 * extent + e.depth;
                let boost = if focal.is_finite() && focal > near {
                    (focal / (focal - near)).min(5.0)
                } else {
                    5.0
                };
                reach *= boost;
            }
            reach * scale
        }
        _ => 0.0,
    };
    // The reflection is projected with the object, so its reach adds to the 3-D reach.
    shadow
        .max(glow)
        .max(reflection + three_d)
        .max(frame)
        .max(0.0)
}

/// Paint slide draw items through a [`SlideTransform`], optionally shifted by `offset`.
#[allow(clippy::cognitive_complexity, clippy::too_many_arguments)]
pub fn paint_items(
    painter: &Painter,
    t: &SlideTransform,
    items: &[DrawItem],
    highlight: Highlight,
    media: Option<(&mut MediaCache, &dyn MediaSource)>,
    theme: Option<&Theme>,
    slide_bg: Option<&Color>,
    offset: (f32, f32),
) {
    paint_items_with_clip(
        painter,
        t,
        items,
        highlight,
        media,
        theme,
        slide_bg,
        offset,
        PaintClip::Slide,
    );
}

/// Controls whether items can extend into the editor's work area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaintClip {
    Slide,
    Painter,
}

/// Paint items with the requested clipping boundary.
#[allow(clippy::cognitive_complexity, clippy::too_many_arguments)]
pub fn paint_items_with_clip(
    painter: &Painter,
    t: &SlideTransform,
    items: &[DrawItem],
    highlight: Highlight,
    media: Option<(&mut MediaCache, &dyn MediaSource)>,
    theme: Option<&Theme>,
    slide_bg: Option<&Color>,
    offset: (f32, f32),
    clip: PaintClip,
) {
    paint_items_with_clip_opts(
        painter, t, items, highlight, media, theme, slide_bg, offset, clip, false,
    );
}

/// Paint items with the requested clipping boundary and web-DOM overlay mode.
#[allow(clippy::cognitive_complexity, clippy::too_many_arguments)]
pub fn paint_items_with_clip_opts(
    painter: &Painter,
    t: &SlideTransform,
    items: &[DrawItem],
    highlight: Highlight,
    media: Option<(&mut MediaCache, &dyn MediaSource)>,
    theme: Option<&Theme>,
    slide_bg: Option<&Color>,
    offset: (f32, f32),
    clip: PaintClip,
    web_dom_overlays: bool,
) {
    paint_items_from(
        painter,
        t,
        items,
        0,
        highlight,
        media,
        theme,
        slide_bg,
        offset,
        clip,
        web_dom_overlays,
    );
}

/// Paint `items[from..]`. The ones before are already painted; they are what a blend mode or a
/// backdrop blur in the rest mixes with.
#[allow(clippy::cognitive_complexity, clippy::too_many_arguments)]
pub(crate) fn paint_items_from(
    painter: &Painter,
    t: &SlideTransform,
    items: &[DrawItem],
    from: usize,
    highlight: Highlight,
    mut media: Option<(&mut MediaCache, &dyn MediaSource)>,
    theme: Option<&Theme>,
    slide_bg: Option<&Color>,
    offset: (f32, f32),
    clip: PaintClip,
    web_dom_overlays: bool,
) {
    let slide_rect = t.slide_rect();
    let slide_painter = match clip {
        PaintClip::Slide => painter.with_clip_rect(slide_rect),
        PaintClip::Painter => painter.clone(),
    };
    let scale = t.scale();

    let slide_bg_rgba =
        coursecraft_course::effective_slide_background(slide_bg, theme.map(|th| &th.background));

    let theme_text_color = theme
        .and_then(|th| crate::color::parse_color(&th.text))
        .unwrap_or_else(|| Color32::from_rgb(0x1F, 0x1F, 0x1F));
    let theme_accent_color = theme
        .and_then(|th| crate::color::parse_color(&th.accent))
        .unwrap_or_else(|| Color32::from_rgb(0x2F, 0x6F, 0xEB));

    let mut used_fade_cache = false;
    let mixing = backdrop::mixing(items);
    let mut i = from;
    while i < items.len() {
        let Some(ga) = items[i].group_anim.as_ref() else {
            let mut painted = backdrop::Painted::Nothing;
            if let Some(mixing) = mixing.iter().find(|m| m.index == i) {
                let scene = backdrop::Scene {
                    painter: &slide_painter,
                    t,
                    highlight: &highlight,
                    media: media.as_ref().map(|(cache, src)| (&**cache, *src)),
                    theme,
                    slide_bg,
                    slide_bg_rgba,
                    text_color: theme_text_color,
                    accent_color: theme_accent_color,
                    offset,
                };
                painted = backdrop::paint_backdrop(&scene, items, *mixing);
            }
            if painted != backdrop::Painted::Object {
                paint_single_item(
                    painter,
                    &slide_painter,
                    slide_rect,
                    t,
                    scale,
                    &items[i],
                    &highlight,
                    media.as_mut().map(|(c, s)| (&mut **c, *s)),
                    slide_bg_rgba,
                    theme,
                    theme_text_color,
                    theme_accent_color,
                    offset,
                    web_dom_overlays,
                );
            }
            paint_marker_card(&slide_painter, t, &items[i], theme_text_color, offset);
            i += 1;
            continue;
        };
        let mut end = i + 1;
        while end < items.len()
            && items[end]
                .group_anim
                .as_ref()
                .is_some_and(|other| other.id == ga.id)
        {
            end += 1;
        }
        let run = &items[i..end];
        let has_mixing = (i..end).any(|idx| mixing.iter().any(|m| m.index == idx));
        if !has_mixing {
            if paint_group_run(
                painter,
                &slide_painter,
                slide_rect,
                t,
                scale,
                ga,
                run,
                &highlight,
                &mut media,
                theme,
                slide_bg,
                slide_bg_rgba,
                theme_text_color,
                theme_accent_color,
                offset,
                web_dom_overlays,
            ) {
                used_fade_cache = true;
            }
        } else if group_anim_visible(ga) {
            let mut k = i;
            while k < end {
                if let Some(m) = mixing.iter().find(|m| m.index == k) {
                    let scene = backdrop::Scene {
                        painter: &slide_painter,
                        t,
                        highlight: &highlight,
                        media: media.as_ref().map(|(cache, src)| (&**cache, *src)),
                        theme,
                        slide_bg,
                        slide_bg_rgba,
                        text_color: theme_text_color,
                        accent_color: theme_accent_color,
                        offset,
                    };
                    let painted = backdrop::paint_backdrop(&scene, items, *m);
                    if painted != backdrop::Painted::Object
                        && paint_group_run(
                            painter,
                            &slide_painter,
                            slide_rect,
                            t,
                            scale,
                            ga,
                            &items[k..=k],
                            &highlight,
                            &mut media,
                            theme,
                            slide_bg,
                            slide_bg_rgba,
                            theme_text_color,
                            theme_accent_color,
                            offset,
                            web_dom_overlays,
                        )
                    {
                        used_fade_cache = true;
                    }
                    k += 1;
                } else {
                    let sub_start = k;
                    while k < end && !mixing.iter().any(|m| m.index == k) {
                        k += 1;
                    }
                    if paint_group_run(
                        painter,
                        &slide_painter,
                        slide_rect,
                        t,
                        scale,
                        ga,
                        &items[sub_start..k],
                        &highlight,
                        &mut media,
                        theme,
                        slide_bg,
                        slide_bg_rgba,
                        theme_text_color,
                        theme_accent_color,
                        offset,
                        web_dom_overlays,
                    ) {
                        used_fade_cache = true;
                    }
                }
            }
        }
        // Cards follow the transformed dots, outside the group's mesh or fade layer.
        for item in run {
            paint_marker_card(&slide_painter, t, item, theme_text_color, offset);
        }
        i = end;
    }

    evict_stale_group_textures(painter.ctx(), used_fade_cache);
    backdrop::evict_stale_backdrops(painter.ctx());
}

const GROUP_FADE_CACHE_ID: &str = "coursecraft-group-fade-cache";
const GROUP_FADE_FLAG_ID: &str = "coursecraft-group-fade-active";

#[derive(Clone, Hash, PartialEq, Eq)]
struct GroupTextureKey {
    id: String,
    pixel_w: u32,
    pixel_h: u32,
    fingerprint: u64,
}

type GroupFadeCache = std::collections::HashMap<GroupTextureKey, (u64, egui::TextureHandle)>;

#[cfg(test)]
pub(crate) fn cached_group_texture(ctx: &egui::Context) -> Option<egui::TextureId> {
    ctx.data(|d| d.get_temp::<GroupFadeCache>(egui::Id::unique(GROUP_FADE_CACHE_ID)))?
        .into_values()
        .max_by_key(|(pass, _)| *pass)
        .map(|(_, tex)| tex.id())
}

fn evict_stale_group_textures(ctx: &egui::Context, used_fade_cache: bool) {
    let flag_id = egui::Id::unique(GROUP_FADE_FLAG_ID);
    let was_active = ctx.data(|d| d.get_temp::<bool>(flag_id).unwrap_or(false));
    if !used_fade_cache && !was_active {
        return;
    }
    let current_pass = ctx.cumulative_pass_nr();
    let cache_id = egui::Id::unique(GROUP_FADE_CACHE_ID);
    ctx.data_mut(|d| {
        let cache = d.get_temp_mut_or_default::<GroupFadeCache>(cache_id);
        cache.retain(|_, (pass, _)| *pass == current_pass);
        let still_active = !cache.is_empty();
        d.insert_temp(flag_id, still_active);
    });
}

fn fnv1a_u64(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

struct FnvWriter(u64);

impl std::fmt::Write for FnvWriter {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0 = fnv1a_u64(self.0, s.as_bytes());
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
fn group_run_fingerprint(
    language: Option<String>,
    id: &str,
    run: &[DrawItem],
    bounds: Rect,
    highlight: &Highlight,
    scale: f32,
    offset: (f32, f32),
    slide_bg_rgba: Option<coursecraft_course::Rgba>,
    theme_text_color: Color32,
    theme_accent_color: Color32,
) -> u64 {
    use std::fmt::Write as _;

    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    if let Some(tag) = language {
        h = fnv1a_u64(h, tag.as_bytes());
        h = fnv1a_u64(h, &[0]);
    }
    h = fnv1a_u64(h, id.as_bytes());
    h = fnv1a_u64(h, &(run.len() as u64).to_le_bytes());
    h = fnv1a_u64(h, &scale.to_bits().to_le_bytes());
    h = fnv1a_u64(h, &offset.0.to_bits().to_le_bytes());
    h = fnv1a_u64(h, &offset.1.to_bits().to_le_bytes());
    h = fnv1a_u64(h, &bounds.min.x.to_bits().to_le_bytes());
    h = fnv1a_u64(h, &bounds.min.y.to_bits().to_le_bytes());
    h = fnv1a_u64(h, &bounds.max.x.to_bits().to_le_bytes());
    h = fnv1a_u64(h, &bounds.max.y.to_bits().to_le_bytes());
    if let Some(bg) = slide_bg_rgba {
        h = fnv1a_u64(h, &[1, bg.r, bg.g, bg.b, bg.a]);
    } else {
        h = fnv1a_u64(h, &[0]);
    }
    h = fnv1a_u64(h, &theme_text_color.to_array());
    h = fnv1a_u64(h, &theme_accent_color.to_array());
    for item in run {
        h = fnv1a_u64(h, &item.rect.min.x.to_bits().to_le_bytes());
        h = fnv1a_u64(h, &item.rect.min.y.to_bits().to_le_bytes());
        h = fnv1a_u64(h, &item.rect.max.x.to_bits().to_le_bytes());
        h = fnv1a_u64(h, &item.rect.max.y.to_bits().to_le_bytes());
        h = fnv1a_u64(h, &item.opacity.to_bits().to_le_bytes());
        h = fnv1a_u64(h, &item.rotation.to_bits().to_le_bytes());
        h = fnv1a_u64(
            h,
            &[
                u8::from(item.flip_h),
                u8::from(item.flip_v),
                u8::from(item.dimmed),
            ],
        );
        h = fnv1a_u64(h, &item.anim.scale.0.to_bits().to_le_bytes());
        h = fnv1a_u64(h, &item.anim.scale.1.to_bits().to_le_bytes());
        if let Some(c) = item.clip {
            h = fnv1a_u64(h, &[1]);
            h = fnv1a_u64(h, &c.min_x.to_bits().to_le_bytes());
            h = fnv1a_u64(h, &c.min_y.to_bits().to_le_bytes());
            h = fnv1a_u64(h, &c.max_x.to_bits().to_le_bytes());
            h = fnv1a_u64(h, &c.max_y.to_bits().to_le_bytes());
        } else {
            h = fnv1a_u64(h, &[0]);
        }
        if let Some(cr) = item.clip_rect {
            h = fnv1a_u64(h, &[1]);
            h = fnv1a_u64(h, &cr.min.x.to_bits().to_le_bytes());
            h = fnv1a_u64(h, &cr.min.y.to_bits().to_le_bytes());
            h = fnv1a_u64(h, &cr.max.x.to_bits().to_le_bytes());
            h = fnv1a_u64(h, &cr.max.y.to_bits().to_le_bytes());
        } else {
            h = fnv1a_u64(h, &[0]);
        }
        if let Some(tint) = item.anim.tint {
            h = fnv1a_u64(h, &[1]);
            h = fnv1a_u64(h, &tint.rgb);
            h = fnv1a_u64(h, &tint.amount.to_bits().to_le_bytes());
        } else {
            h = fnv1a_u64(h, &[0]);
        }
        if let Some(ms) = item.media_time_ms {
            h = fnv1a_u64(h, &[1]);
            h = fnv1a_u64(h, &ms.to_le_bytes());
        } else {
            h = fnv1a_u64(h, &[0]);
        }
        let is_pressed = item.hit != Hit::None && highlight.pressed.as_ref() == Some(&item.hit);
        let is_hovered = item.hit != Hit::None && highlight.hovered.as_ref() == Some(&item.hit);
        h = fnv1a_u64(h, &[u8::from(is_pressed), u8::from(is_hovered)]);
        let mut w = FnvWriter(h);
        let _ = write!(
            w,
            "{:?}|{:?}|{:?}|{:?}|{:?}",
            item.visual, item.anim.mask, item.shadow, item.glow, item.mark
        );
        h = w.0;
    }
    h
}

/// The picture or animation the visual loads by itself, or a video's poster.
fn visual_media(visual: &Visual) -> Option<&str> {
    match visual {
        Visual::Image { src, .. } | Visual::Lottie { src, .. } => Some(src),
        Visual::Video { poster, .. } => poster.as_deref(),
        Visual::Shape { fill_style, .. } | Visual::Button { fill_style, .. } => {
            fill_picture(fill_style.as_ref())
        }
        Visual::Path(path) => fill_picture(path.fill_style.as_ref()),
        _ => None,
    }
}

fn fill_picture(style: Option<&ResolvedFill>) -> Option<&str> {
    match style {
        Some(ResolvedFill::Picture { src, .. }) => Some(src),
        _ => None,
    }
}

fn run_has_volatile_media(run: &[DrawItem], media_source: Option<&dyn MediaSource>) -> bool {
    let Some(src_provider) = media_source else {
        return false;
    };
    run.iter().any(|item| {
        matches!(
            item.visual,
            Visual::Video {
                playing: true,
                new_window: false,
                ..
            }
        ) || visual_media(&item.visual)
            .is_some_and(|src| matches!(src_provider.get(src), MediaFetch::Pending))
    })
}

fn outline_margin(item: &DrawItem, scale: f32) -> f32 {
    let width = match &item.visual {
        Visual::Shape {
            outline: Some(o), ..
        }
        | Visual::Text {
            outline: Some(o), ..
        }
        | Visual::Button {
            outline: Some(o), ..
        }
        | Visual::Image {
            outline: Some(o), ..
        } => o.width,
        Visual::Path(path) => path.outline.as_ref().map_or(0.0, |o| o.width),
        Visual::Icon(icon) => crate::vector_icon::outline_width(icon),
        _ => 0.0,
    };
    if width.is_finite() && width > 0.0 {
        width * scale
    } else {
        0.0
    }
}

fn rect_is_finite(r: Rect) -> bool {
    r.min.x.is_finite() && r.min.y.is_finite() && r.max.x.is_finite() && r.max.y.is_finite()
}

pub(crate) fn items_drawn_bounds(
    t: &SlideTransform,
    items: &[DrawItem],
    offset: (f32, f32),
) -> Option<Rect> {
    let scale = t.scale();
    let mut bounds: Option<Rect> = None;
    for item in items {
        if item.opacity <= 0.0 {
            continue;
        }
        let shifted = Rect::from_min_size(
            pos2(item.rect.min.x + offset.0, item.rect.min.y + offset.1),
            item.rect.size(),
        );
        let visual = t.to_screen_rect(shifted);
        let margin = effect_margin(item, scale) + outline_margin(item, scale);
        let rot = if item.rotation.is_finite() {
            item.rotation
        } else {
            0.0
        };
        let mut item_bounds =
            transformed_bounds(visual.expand(margin), rot, item.flip_h, item.flip_v);
        if matches!(item.visual, Visual::Marker { open: true, .. })
            && let Some(card) = item.marker_card_rect()
        {
            let shifted_card = Rect::from_min_size(
                pos2(card.min.x + offset.0, card.min.y + offset.1),
                card.size(),
            );
            let card_screen = t.to_screen_rect(shifted_card);
            if rect_is_finite(card_screen) {
                item_bounds = item_bounds.union(card_screen);
            }
        }
        if !rect_is_finite(item_bounds) || !item_bounds.is_positive() {
            continue;
        }
        bounds = Some(match bounds {
            None => item_bounds,
            Some(b) => b.union(item_bounds),
        });
    }
    bounds
}

fn group_run_bounds(
    t: &SlideTransform,
    slide_rect: Rect,
    source_clip: Rect,
    scale: f32,
    run: &[DrawItem],
    offset: (f32, f32),
) -> Option<Rect> {
    let expanded = items_drawn_bounds(t, run, offset)?.expand(2.0);
    let clipped = if rect_is_finite(source_clip) {
        expanded.intersect(source_clip)
    } else if rect_is_finite(expanded) {
        let max_extent = (coursecraft_course::MAX_OBJECT_FRAME_SIZE * scale.max(1.0)).min(1e6);
        let origin = if rect_is_finite(slide_rect) {
            slide_rect.center()
        } else {
            Pos2::ZERO
        };
        let sane = Rect::from_center_size(origin, vec2(max_extent * 2.0, max_extent * 2.0));
        expanded.intersect(sane)
    } else {
        return None;
    };
    (rect_is_finite(clipped)
        && clipped.is_positive()
        && clipped.width().is_finite()
        && clipped.height().is_finite())
    .then_some(clipped)
}

/// Appends the screen-space drawn bounds (including rotation, effects,
/// group animation, clip, and open marker cards) of `item` to `out`.
pub(crate) fn item_drawn_screen_rects(t: &SlideTransform, item: &DrawItem, out: &mut Vec<Rect>) {
    if !item.opacity.is_finite() || item.opacity <= 0.0 {
        return;
    }
    let (anim_sx, anim_sy) = item.anim.scale;
    if !(anim_sx.is_finite() && anim_sy.is_finite()) || anim_sx < 1e-4 || anim_sy < 1e-4 {
        return;
    }
    if let Some(ga) = &item.group_anim {
        let (gx, gy) = ga.sample.scale;
        if !ga.sample.opacity.is_finite()
            || ga.sample.opacity <= 0.0
            || !gx.is_finite()
            || !gy.is_finite()
            || gx < 1e-4
            || gy < 1e-4
        {
            return;
        }
    }
    if matches!(
        item.visual,
        Visual::Hotspot {
            authoring: false,
            ..
        }
    ) {
        return;
    }
    let slide_rect = t.slide_rect();
    if matches!(item.visual, Visual::Spotlight { .. }) {
        if rect_is_finite(slide_rect) && slide_rect.is_positive() {
            out.push(slide_rect);
        }
        return;
    }
    let scale = t.scale();
    let visual = t.to_screen_rect(item.rect);
    let margin = effect_margin(item, scale) + outline_margin(item, scale);
    let rot = if item.rotation.is_finite() {
        item.rotation
    } else {
        0.0
    };
    let mut bounds = transformed_bounds(visual.expand(margin), rot, item.flip_h, item.flip_v);
    if let Some(ga) = &item.group_anim {
        let sx = if ga.sample.scale.0.is_finite() {
            ga.sample.scale.0.max(0.0)
        } else {
            1.0
        };
        let sy = if ga.sample.scale.1.is_finite() {
            ga.sample.scale.1.max(0.0)
        } else {
            1.0
        };
        let g_rot = if ga.sample.rotation_deg.is_finite() {
            ga.sample.rotation_deg
        } else {
            0.0
        };
        let g_off_x = if ga.sample.offset.0.is_finite() {
            ga.sample.offset.0
        } else {
            0.0
        };
        let g_off_y = if ga.sample.offset.1.is_finite() {
            ga.sample.offset.1
        } else {
            0.0
        };
        let group_center = t.to_screen_pos(ga.frame.center());
        let (sin_a, cos_a) = g_rot.to_radians().sin_cos();
        let corners = [
            bounds.left_top(),
            bounds.right_top(),
            bounds.right_bottom(),
            bounds.left_bottom(),
        ];
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for c in corners {
            let dx = (c.x - group_center.x) * sx;
            let dy = (c.y - group_center.y) * sy;
            let rx = group_center.x + dx * cos_a - dy * sin_a + g_off_x * scale;
            let ry = group_center.y + dx * sin_a + dy * cos_a + g_off_y * scale;
            min_x = min_x.min(rx);
            min_y = min_y.min(ry);
            max_x = max_x.max(rx);
            max_y = max_y.max(ry);
        }
        bounds = Rect::from_min_max(pos2(min_x, min_y), pos2(max_x, max_y));
    }
    if let Some(clip) = item.clip_rect {
        bounds = bounds.intersect(t.to_screen_rect(clip));
    }
    bounds = bounds.intersect(slide_rect);
    if rect_is_finite(bounds) && bounds.is_positive() {
        out.push(bounds);
    }
    if matches!(item.visual, Visual::Marker { open: true, .. })
        && let Some(card) = item.marker_card_rect()
    {
        let card_screen = t.to_screen_rect(card).intersect(slide_rect);
        if rect_is_finite(card_screen) && card_screen.is_positive() {
            out.push(card_screen);
        }
    }
}

fn group_anim_visible(ga: &crate::compose::GroupAnim) -> bool {
    let fin = |v: f32, d: f32| if v.is_finite() { v } else { d };
    let sx = fin(ga.sample.scale.0, 1.0).max(0.0);
    let sy = fin(ga.sample.scale.1, 1.0).max(0.0);
    let opacity = fin(ga.sample.opacity, 1.0).clamp(0.0, 1.0);
    sx >= 1e-4 && sy >= 1e-4 && opacity > 0.0
}

pub(super) fn group_transformed_bounds(
    t: &SlideTransform,
    bounds: Rect,
    ga: &crate::compose::GroupAnim,
    offset: (f32, f32),
) -> Rect {
    let scale = t.scale();
    let sx = if ga.sample.scale.0.is_finite() {
        ga.sample.scale.0.max(0.0)
    } else {
        1.0
    };
    let sy = if ga.sample.scale.1.is_finite() {
        ga.sample.scale.1.max(0.0)
    } else {
        1.0
    };
    let g_rot = if ga.sample.rotation_deg.is_finite() {
        ga.sample.rotation_deg
    } else {
        0.0
    };
    let g_off_x = if ga.sample.offset.0.is_finite() {
        ga.sample.offset.0
    } else {
        0.0
    };
    let g_off_y = if ga.sample.offset.1.is_finite() {
        ga.sample.offset.1
    } else {
        0.0
    };
    let group_center = t.to_screen_pos(ga.frame.translate(vec2(offset.0, offset.1)).center());
    let (sin_a, cos_a) = g_rot.to_radians().sin_cos();
    let corners = [
        bounds.left_top(),
        bounds.right_top(),
        bounds.right_bottom(),
        bounds.left_bottom(),
    ];
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for c in corners {
        let dx = (c.x - group_center.x) * sx;
        let dy = (c.y - group_center.y) * sy;
        let rx = group_center.x + dx * cos_a - dy * sin_a + g_off_x * scale;
        let ry = group_center.y + dx * sin_a + dy * cos_a + g_off_y * scale;
        min_x = min_x.min(rx);
        min_y = min_y.min(ry);
        max_x = max_x.max(rx);
        max_y = max_y.max(ry);
    }
    Rect::from_min_max(pos2(min_x, min_y), pos2(max_x, max_y))
}

#[allow(clippy::too_many_arguments)]
fn paint_group_run(
    painter: &Painter,
    slide_painter: &Painter,
    slide_rect: Rect,
    t: &SlideTransform,
    scale: f32,
    ga: &crate::compose::GroupAnim,
    run: &[DrawItem],
    highlight: &Highlight,
    media: &mut Option<(&mut MediaCache, &dyn MediaSource)>,
    theme: Option<&Theme>,
    slide_bg: Option<&Color>,
    slide_bg_rgba: Option<coursecraft_course::Rgba>,
    theme_text_color: Color32,
    theme_accent_color: Color32,
    offset: (f32, f32),
    web_dom_overlays: bool,
) -> bool {
    let fin = |v: f32, d: f32| if v.is_finite() { v } else { d };
    let sx = fin(ga.sample.scale.0, 1.0).max(0.0);
    let sy = fin(ga.sample.scale.1, 1.0).max(0.0);
    if sx < 1e-4 || sy < 1e-4 {
        return false;
    }
    let opacity = fin(ga.sample.opacity, 1.0).clamp(0.0, 1.0);
    if opacity <= 0.0 {
        return false;
    }
    let rot = fin(ga.sample.rotation_deg, 0.0);
    let slide_off = vec2(fin(ga.sample.offset.0, 0.0), fin(ga.sample.offset.1, 0.0));
    let screen_off = slide_off * scale;
    if !screen_off.x.is_finite() || !screen_off.y.is_finite() {
        return false;
    }

    let shifted_group_frame = ga.frame.translate(vec2(offset.0, offset.1));
    let group_screen_frame = t.to_screen_rect(shifted_group_frame);
    // Cull in the group's untransformed space so moving groups can enter the viewport.
    let group_center = group_screen_frame.center();
    let raw_clip = slide_painter.clip_rect();
    if !raw_clip.is_positive() {
        return false;
    }
    let source_clip =
        if rect_is_finite(raw_clip) && group_center.x.is_finite() && group_center.y.is_finite() {
            let clip = raw_clip.translate(-screen_off);
            if rect_is_finite(clip) {
                let mut computed = Rect::NOTHING;
                let mut all_finite = true;
                for corner in [
                    clip.left_top(),
                    clip.right_top(),
                    clip.left_bottom(),
                    clip.right_bottom(),
                ] {
                    let p = crate::compose::rotate_point(corner, group_center, -rot) - group_center;
                    let mapped = group_center + vec2(p.x / sx, p.y / sy);
                    if mapped.x.is_finite() && mapped.y.is_finite() {
                        computed.extend_with(mapped);
                    } else {
                        all_finite = false;
                        break;
                    }
                }
                if all_finite && rect_is_finite(computed) {
                    computed
                } else {
                    Rect::EVERYTHING
                }
            } else {
                Rect::EVERYTHING
            }
        } else {
            Rect::EVERYTHING
        };

    let translated_frame = shifted_group_frame.translate(slide_off);
    let anim_slide_frame = Rect::from_center_size(
        translated_frame.center(),
        vec2(
            translated_frame.width() * sx,
            translated_frame.height() * sy,
        ),
    );
    let anim_screen_frame = t.to_screen_rect(anim_slide_frame);

    let mut mask_polys: Option<Vec<Vec<Pos2>>> = ga.sample.mask.as_ref().map(|m| {
        let placed = crate::compose::PlacedMask {
            mask: m.clone(),
            frame: anim_slide_frame,
            rotation: rot,
        };
        placed
            .slide_polys(egui::Vec2::ZERO)
            .into_iter()
            .map(|poly| poly.into_iter().map(|p| t.to_screen_pos(p)).collect())
            .collect()
    });
    if let Some(frac) = ga.sample.clip {
        let sub = Rect::from_min_max(
            pos2(
                anim_screen_frame.min.x + frac.min_x * anim_screen_frame.width(),
                anim_screen_frame.min.y + frac.min_y * anim_screen_frame.height(),
            ),
            pos2(
                anim_screen_frame.min.x + frac.max_x * anim_screen_frame.width(),
                anim_screen_frame.min.y + frac.max_y * anim_screen_frame.height(),
            ),
        );
        let c = anim_screen_frame.center();
        let quad: Vec<Pos2> = [
            sub.left_top(),
            sub.right_top(),
            sub.right_bottom(),
            sub.left_bottom(),
        ]
        .into_iter()
        .map(|corner| crate::compose::rotate_point(corner, c, rot))
        .collect();
        mask_polys = Some(match mask_polys {
            Some(polys) => polys
                .iter()
                .map(|poly| crate::mesh_post::intersect_convex(poly, &quad))
                .filter(|poly| poly.len() >= 3)
                .collect(),
            None => vec![quad],
        });
    }

    let visible_count = run.iter().filter(|it| it.opacity > 0.0).count();
    let use_offscreen = opacity < 0.999 && visible_count >= 2;

    let group_post = crate::mesh_post::MeshPost {
        centre: group_screen_frame.center(),
        scale: (sx, sy),
        rotation: rot,
        flip_h: false,
        flip_v: false,
        offset: screen_off,
        mask: mask_polys.as_deref(),
        tint: ga.sample.tint,
        opacity: if use_offscreen { 1.0 } else { opacity },
    };

    if !use_offscreen {
        let group_marker = slide_painter.add(egui::Shape::Noop);
        let source_painter = Painter::new(
            slide_painter.ctx().clone(),
            slide_painter.layer_id(),
            source_clip,
        );
        for item in run {
            paint_single_item(
                painter,
                &source_painter,
                slide_rect,
                t,
                scale,
                item,
                highlight,
                media.as_mut().map(|(c, s)| (&mut **c, *s)),
                slide_bg_rgba,
                theme,
                theme_text_color,
                theme_accent_color,
                offset,
                web_dom_overlays,
            );
        }
        transform_painted_shapes(slide_painter, group_marker, &group_post);
        return false;
    }

    let Some(bounds) = group_run_bounds(t, slide_rect, source_clip, scale, run, offset) else {
        return false;
    };
    let ppp = {
        let p = painter.pixels_per_point();
        if p.is_finite() && p > 0.0 { p } else { 1.0 }
    };
    let raw_w = (bounds.width() * ppp).ceil().max(1.0);
    let raw_h = (bounds.height() * ppp).ceil().max(1.0);
    let max_dim = raw_w.max(raw_h);
    let eff_ppp = if max_dim > 2048.0 {
        ppp * (2048.0 / max_dim)
    } else {
        ppp
    };
    let pixel_w = (bounds.width() * eff_ppp).ceil().clamp(1.0, 2048.0) as u32;
    let pixel_h = (bounds.height() * eff_ppp).ceil().clamp(1.0, 2048.0) as u32;

    let media_source = media.as_ref().map(|(_, src)| *src);
    let volatile_media = run_has_volatile_media(run, media_source);
    let fingerprint = group_run_fingerprint(
        crate::text_layout::text_language(painter.ctx()),
        &ga.id,
        run,
        bounds,
        highlight,
        scale,
        offset,
        slide_bg_rgba,
        theme_text_color,
        theme_accent_color,
    );
    // Text drawn before a font arrived must not stay.
    let fingerprint = fnv1a_u64(
        fingerprint,
        &crate::font::font_epoch(painter.ctx()).to_le_bytes(),
    );
    let key = GroupTextureKey {
        id: ga.id.clone(),
        pixel_w,
        pixel_h,
        fingerprint,
    };

    let ctx = painter.ctx();
    let current_pass = ctx.cumulative_pass_nr();
    let cache_id = egui::Id::unique(GROUP_FADE_CACHE_ID);
    let flag_id = egui::Id::unique(GROUP_FADE_FLAG_ID);

    let cached_tex = if volatile_media {
        None
    } else {
        ctx.data_mut(|d| {
            let found = {
                let cache = d.get_temp_mut_or_default::<GroupFadeCache>(cache_id);
                if let Some((pass, tex)) = cache.get_mut(&key) {
                    *pass = current_pass;
                    Some(tex.clone())
                } else {
                    None
                }
            };
            if found.is_some() {
                d.insert_temp(flag_id, true);
            }
            found
        })
    };

    let tex = if let Some(tex) = cached_tex {
        tex
    } else {
        let Some(img) = crate::offscreen::render_group_to_rgba(
            ctx,
            t,
            bounds,
            pixel_w,
            pixel_h,
            run,
            highlight.clone(),
            media_source,
            theme,
            slide_bg,
            offset,
        ) else {
            return false;
        };
        let pixels: Vec<Color32> = img
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| Color32::from_rgba_premultiplied(c[0], c[1], c[2], c[3]))
            .collect();
        let color_image = egui::ColorImage {
            size: [img.width as usize, img.height as usize],
            source_size: vec2(img.width as f32, img.height as f32),
            pixels,
        };
        let handle = ctx.load_texture(
            format!("coursecraft-group-{}", ga.id),
            color_image,
            egui::TextureOptions::LINEAR,
        );
        ctx.data_mut(|d| {
            {
                let cache = d.get_temp_mut_or_default::<GroupFadeCache>(cache_id);
                cache.insert(key, (current_pass, handle.clone()));
            }
            d.insert_temp(flag_id, true);
        });
        handle
    };

    let zoom =
        (pixel_w as f32 / bounds.width().max(1e-4)).min(pixel_h as f32 / bounds.height().max(1e-4));
    let uv = Rect::from_min_max(
        Pos2::ZERO,
        pos2(
            (bounds.width() * zoom / pixel_w as f32).clamp(0.0, 1.0),
            (bounds.height() * zoom / pixel_h as f32).clamp(0.0, 1.0),
        ),
    );
    let group_marker = slide_painter.add(egui::Shape::Noop);
    let tint = Color32::WHITE.linear_multiply(opacity);
    slide_painter.image(tex.id(), bounds, uv, tint);
    transform_painted_shapes(slide_painter, group_marker, &group_post);
    true
}

#[allow(clippy::cognitive_complexity, clippy::too_many_arguments)]
fn paint_single_item(
    painter: &Painter,
    slide_painter: &Painter,
    slide_rect: Rect,
    t: &SlideTransform,
    scale: f32,
    item: &DrawItem,
    highlight: &Highlight,
    mut media: Option<(&mut MediaCache, &dyn MediaSource)>,
    slide_bg_rgba: Option<coursecraft_course::Rgba>,
    theme: Option<&Theme>,
    theme_text_color: Color32,
    theme_accent_color: Color32,
    offset: (f32, f32),
    web_dom_overlays: bool,
) {
    if item.opacity <= 0.0 {
        return;
    }
    if matches!(
        item.visual,
        Visual::Hotspot {
            authoring: false,
            ..
        }
    ) {
        return;
    }
    let is_pressed = item.hit != Hit::None && highlight.pressed.as_ref() == Some(&item.hit);
    let is_hovered = item.hit != Hit::None && highlight.hovered.as_ref() == Some(&item.hit);

    let shifted_item_rect = Rect::from_min_size(
        pos2(item.rect.min.x + offset.0, item.rect.min.y + offset.1),
        item.rect.size(),
    );
    // `visual_rect` is where the item shows; `screen_rect` is where its content is laid
    // out before the animation scale shrinks or grows the painted meshes onto it.
    let visual_rect = t.to_screen_rect(shifted_item_rect);
    let look = &item.anim;
    let (anim_sx, anim_sy) = look.scale;
    if !(anim_sx.is_finite() && anim_sy.is_finite()) || anim_sx < 1e-4 || anim_sy < 1e-4 {
        return;
    }
    let screen_rect = if look.scale == (1.0, 1.0) {
        visual_rect
    } else {
        Rect::from_center_size(
            visual_rect.center(),
            vec2(
                visual_rect.width() / anim_sx,
                visual_rect.height() / anim_sy,
            ),
        )
    };
    let op = item.opacity;
    let rotation = if item.rotation.is_finite() {
        item.rotation
    } else {
        0.0
    };
    let (flip_h, flip_v) = if matches!(item.visual, Visual::Chart(_)) {
        (false, false)
    } else {
        (item.flip_h, item.flip_v)
    };
    let slide_effect = matches!(
        item.visual,
        Visual::Spotlight { .. } | Visual::DialogScrim { .. }
    );
    let effect_painter;
    let slide_painter = if slide_effect {
        effect_painter =
            slide_painter.with_clip_rect(slide_rect.translate(vec2(offset.0, offset.1) * scale));
        &effect_painter
    } else {
        slide_painter
    };
    let effective_clip = slide_painter.clip_rect();
    let margin = effect_margin(item, scale) + outline_margin(item, scale) + 2.0;
    if !slide_effect
        && !matches!(item.visual, Visual::Marker { open: true, .. })
        && !transformed_bounds(visual_rect.expand(margin), rotation, flip_h, flip_v)
            .intersects(effective_clip)
    {
        return;
    }
    let animated = !look.is_identity();
    let transformed = rotation != 0.0 || flip_h || flip_v || animated;
    let mut mask_polys: Option<Vec<Vec<egui::Pos2>>> = look.mask.as_ref().map(|m| {
        m.slide_polys(vec2(offset.0, offset.1))
            .into_iter()
            .map(|poly| poly.into_iter().map(|p| t.to_screen_pos(p)).collect())
            .collect()
    });
    // The rectangular reveal clip, in screen space, when the item is rotated or
    // flipped. A painter clip rect is axis-aligned and applies to the turned
    // meshes, so it would cut the wrong region: the clip becomes a quad that is
    // turned with the item and joins the mask instead.
    let sub_screen = item.clip.map(|frac| {
        let sub_x = shifted_item_rect.min.x + frac.min_x * shifted_item_rect.width();
        let sub_y = shifted_item_rect.min.y + frac.min_y * shifted_item_rect.height();
        let sub_w = (frac.max_x - frac.min_x) * shifted_item_rect.width();
        let sub_h = (frac.max_y - frac.min_y) * shifted_item_rect.height();
        t.to_screen_rect(Rect::from_min_size(pos2(sub_x, sub_y), vec2(sub_w, sub_h)))
    });
    let turned = rotation != 0.0 || flip_h || flip_v;
    if let Some(sub) = sub_screen
        && turned
    {
        let centre = visual_rect.center();
        let quad: Vec<Pos2> = [
            sub.left_top(),
            sub.right_top(),
            sub.right_bottom(),
            sub.left_bottom(),
        ]
        .into_iter()
        .map(|corner| {
            crate::compose::flip_point(
                crate::compose::rotate_point(corner, centre, rotation),
                centre,
                flip_h,
                flip_v,
            )
        })
        .collect();
        mask_polys = Some(match mask_polys {
            Some(polys) => polys
                .iter()
                .map(|poly| crate::mesh_post::intersect_convex(poly, &quad))
                .filter(|poly| poly.len() >= 3)
                .collect(),
            None => vec![quad],
        });
    }
    let post = crate::mesh_post::MeshPost {
        centre: screen_rect.center(),
        scale: look.scale,
        rotation,
        flip_h,
        flip_v,
        offset: egui::Vec2::ZERO,
        mask: mask_polys.as_deref(),
        tint: look.tint,
        opacity: 1.0,
    };

    let mut item_painter = if let Some(screen_sub) = sub_screen {
        let clip = if transformed {
            let effect_margin = effect_margin(item, scale);
            let bounds =
                transformed_bounds(visual_rect.expand(effect_margin), rotation, flip_h, flip_v);
            let bounds = bounds.intersect(effective_clip);
            if turned {
                // The quad in the mask does the cutting.
                bounds
            } else {
                bounds.intersect(screen_sub)
            }
        } else {
            screen_sub.intersect(effective_clip)
        };
        slide_painter.with_clip_rect(clip)
    } else {
        slide_painter.clone()
    };

    if let Some(clip_rect) = item.clip_rect
        && clip_rect.is_positive()
    {
        let screen_clip = t.to_screen_rect(clip_rect.translate(vec2(offset.0, offset.1)));
        let current = item_painter.clip_rect();
        item_painter = item_painter.with_clip_rect(current.intersect(screen_clip));
    }

    let mut marker = transformed.then(|| item_painter.add(egui::Shape::Noop));

    match &item.visual {
        Visual::Text {
            runs,
            align,
            valign,
            paragraphs,
            autofit,
            outline,
            fill,
            wrap,
            insets,
            direction,
            columns,
            column_gap,
            scroll: _,
        } => {
            if let Some(fill) = fill {
                item_painter.rect_filled(
                    screen_rect,
                    egui::CornerRadius::ZERO,
                    apply_dim(*fill, item.dimmed, op),
                );
            }
            if let Some(outline) = outline {
                let resolved = dimmed_outline(outline, item.dimmed, op);
                paint_outline(
                    &item_painter,
                    screen_rect,
                    ShapeKind::Rectangle,
                    &[],
                    &resolved,
                    scale,
                );
            }
            // A flipped text box mirrors its outline but not its glyphs, so the
            // glyphs, their shadow and glow all go in the second group, which is
            // turned to match the outline instead of being mirrored.
            let text_marker = if (item.flip_h || item.flip_v)
                && let Some(shape_marker) = marker.take()
            {
                transform_painted_shapes(&item_painter, shape_marker, &post);
                (rotation != 0.0 || animated).then(|| item_painter.add(egui::Shape::Noop))
            } else {
                None
            };
            // Text taller than its box is laid out at its own height, moved, and cut at the box.
            let scrolled = crate::text_scroll::scrolled(item_painter.ctx(), item);
            let (text_rect, valign, text_painter) = match &scrolled {
                Some(text) => (
                    text.content_rect(screen_rect, scale),
                    &VAlign::Top,
                    item_painter.with_clip_rect(item_painter.clip_rect().intersect(screen_rect)),
                ),
                None => (screen_rect, valign, item_painter.clone()),
            };
            for shadow in outer_shadows(item_painter.ctx(), item.shadow.as_ref()) {
                paint_text_effect(
                    &text_painter,
                    text_rect,
                    scale,
                    runs,
                    paragraphs,
                    align,
                    valign,
                    *autofit,
                    shadow.color,
                    (shadow.offset_x * scale, shadow.offset_y * scale),
                    shadow.blur * scale,
                    false,
                    (*wrap, *insets, *direction, *columns, *column_gap),
                    item.dimmed,
                    op,
                );
            }
            if let Some(glow) = &item.glow {
                paint_text_effect(
                    &text_painter,
                    text_rect,
                    scale,
                    runs,
                    paragraphs,
                    align,
                    valign,
                    *autofit,
                    glow.color,
                    (0.0, 0.0),
                    glow.size * scale,
                    true,
                    (*wrap, *insets, *direction, *columns, *column_gap),
                    item.dimmed,
                    op,
                );
            }
            paint_text_with_options(
                &text_painter,
                text_rect,
                scale,
                runs,
                paragraphs,
                align,
                valign,
                *autofit,
                *wrap,
                *insets,
                *direction,
                *columns,
                *column_gap,
                item.dimmed,
                op,
                theme_text_color,
            );
            if let Some(text) = &scrolled
                && let Some(thumb) = text.thumb
            {
                paint_scroll_panel(
                    &item_painter,
                    screen_rect,
                    scale,
                    text.content_height,
                    coursecraft_course::ScrollBar::Visible,
                    false,
                    Some(t.to_screen_rect(thumb.translate(vec2(offset.0, offset.1)))),
                    item.dimmed,
                    op,
                    theme_text_color,
                );
            }
            if let Some(tm) = text_marker {
                transform_painted_shapes(&item_painter, tm, &post.unmirrored_text());
            }
        }
        Visual::Button {
            label,
            runs: state_runs,
            auto_ink,
            fill,
            fill_style,
            text_style,
            hover_fill,
            down_fill,
            down_has_fill_style,
            disabled,
            icon: button_icon,
            outline: button_outline,
            fx: object_fx,
        } => {
            let (effective_fill, solid_override) = resolve_pointer_fill(
                *fill,
                *hover_fill,
                *down_fill,
                *down_has_fill_style,
                *disabled,
                is_hovered,
                is_pressed,
                true,
            );
            // An icon takes a slot of the button; the label gets the rest (M83 step C).
            let icon_layout = button_icon.as_ref().map(|bi| {
                crate::button_icon::layout(screen_rect, scale, bi.position, !label.is_empty())
            });
            let label_rect = icon_layout.and_then(|l| l.label).unwrap_or(screen_rect);
            let show_label = icon_layout.is_none_or(|l| l.label.is_some());
            let (button_kind, button_adjust) = button_shape(screen_rect, scale);
            let fill_fx = picture_fx::fx_for(
                object_fx.soft_edge,
                object_fx.reflection.as_ref(),
                scale,
                screen_rect.size(),
            )
            .with_3d(
                object_fx.effect_3d.as_ref(),
                screen_rect,
                scale,
                crate::design::paint_quality(painter.ctx()).projected_3d,
            );
            let fill_fx = fill_fx.is_active().then_some(fill_fx);
            let has_fill = (!solid_override && fill_style.is_some()) || effective_fill.a() > 0;
            if has_fill {
                for shadow in outer_shadows(item_painter.ctx(), item.shadow.as_ref()) {
                    paint_shape_effect(
                        &item_painter,
                        screen_rect,
                        button_kind,
                        &button_adjust,
                        shadow.color,
                        (shadow.offset_x * scale, shadow.offset_y * scale),
                        shadow.blur * scale,
                        false,
                        item.dimmed,
                        op,
                    );
                }
                if let Some(glow) = &item.glow {
                    paint_shape_effect(
                        &item_painter,
                        screen_rect,
                        button_kind,
                        &button_adjust,
                        glow.color,
                        (0.0, 0.0),
                        glow.size * scale,
                        true,
                        item.dimmed,
                        op,
                    );
                }
            }

            let fill_color = apply_dim(effective_fill, item.dimmed, op);
            let mut drawn = false;
            if !solid_override {
                match fill_style {
                    Some(ResolvedFill::Picture {
                        src,
                        tile,
                        cover,
                        tile_scale,
                    }) => {
                        drawn = paint_picture_fill(
                            &item_painter,
                            screen_rect,
                            button_kind,
                            &button_adjust,
                            src,
                            *tile,
                            *cover,
                            FULL_UV,
                            *tile_scale,
                            scale,
                            item.dimmed,
                            op,
                            &mut media,
                            None,
                            fill_fx.as_ref(),
                        );
                    }
                    Some(style) => {
                        paint_gradient_fill(
                            &item_painter,
                            screen_rect,
                            button_kind,
                            &button_adjust,
                            style,
                            item.dimmed,
                            op,
                            fill_fx.as_ref(),
                        );
                        drawn = true;
                    }
                    None => {}
                }
            }
            if !drawn {
                if fill_fx.is_some() {
                    paint_shape_fx(
                        &item_painter,
                        screen_rect,
                        button_kind,
                        &button_adjust,
                        fill_color,
                        fill_fx.as_ref(),
                    );
                } else {
                    let radius = (6.0 * scale).clamp(0.0, 255.0).round() as u8;
                    item_painter.rect_filled(screen_rect, CornerRadius::same(radius), fill_color);
                }
            }
            if has_fill {
                paint_inner_shadows(
                    &item_painter,
                    screen_rect,
                    button_kind,
                    &button_adjust,
                    &InnerShadows::new(item.shadow.as_ref(), scale, item.dimmed, op),
                    fill_fx.as_ref(),
                );
            }
            if let Some(outline) = button_outline {
                let resolved = dimmed_outline(outline, item.dimmed, op);
                paint_outline(
                    &item_painter,
                    screen_rect,
                    button_kind,
                    &button_adjust,
                    &resolved,
                    scale,
                );
            }

            if text_style.is_some() || !state_runs.is_empty() {
                if !label.is_empty() && show_label {
                    if (item.flip_h || item.flip_v)
                        && let Some(shape_marker) = marker.take()
                    {
                        transform_painted_shapes(&item_painter, shape_marker, &post);
                    }
                    let text_marker = ((item.flip_h || item.flip_v)
                        && (rotation != 0.0 || animated))
                        .then(|| item_painter.add(egui::Shape::Noop));
                    let mut runs = button_label_runs(label, state_runs, text_style.as_ref());
                    apply_button_auto_ink(
                        &mut runs,
                        auto_ink,
                        button_auto_ink(effective_fill, slide_bg_rgba),
                    );
                    let (align, valign, wrap, insets, direction) =
                        button_text_layout(text_style.as_ref());
                    if label_rect.width() > 0.0 && label_rect.height() > 0.0 {
                        paint_text_with_options(
                            &item_painter,
                            label_rect,
                            scale,
                            &runs,
                            &[],
                            &align,
                            &valign,
                            coursecraft_course::Autofit::None,
                            wrap,
                            insets,
                            direction,
                            1,
                            coursecraft_course::DEFAULT_COLUMN_GAP,
                            item.dimmed,
                            op,
                            theme_text_color,
                        );
                    }
                    if let Some(tm) = text_marker {
                        transform_painted_shapes(&item_painter, tm, &post.unmirrored_text());
                    }
                }
            } else if show_label {
                let font_size = (20.0 * scale).max(1.0);
                let font_id = crate::font::question_body_font(item_painter.ctx(), theme, font_size);
                let [r, g, b, a] = effective_fill.to_srgba_unmultiplied();
                let label_rgba = coursecraft_course::button_label_color(
                    coursecraft_course::Rgba { r, g, b, a },
                    slide_bg_rgba,
                );
                let label_color = Color32::from_rgba_unmultiplied(
                    label_rgba.r,
                    label_rgba.g,
                    label_rgba.b,
                    label_rgba.a,
                );
                let text_color = apply_dim(label_color, item.dimmed, op);
                crate::font::ensure_family_coverage(item_painter.ctx(), &font_id.family, label);
                let mut job = egui::text::LayoutJob::simple(
                    label.clone(),
                    font_id,
                    text_color,
                    label_rect.width().max(0.0),
                );
                job.language = crate::text_layout::text_language(item_painter.ctx());
                job.halign = egui::Align::Center;
                let galley = item_painter.layout_job(job);
                let text_pos = pos2(
                    label_rect.center().x,
                    label_rect.center().y - galley.size().y * 0.5,
                );
                item_painter.galley(text_pos, galley, text_color);
            }
            if let (Some(bi), Some(layout)) = (button_icon.as_ref(), icon_layout) {
                // The icon follows the label's ink unless the author coloured it. Like
                // the label, flips move it but never mirror it.
                let auto = button_auto_ink(effective_fill, slide_bg_rgba);
                let label_ink = match (state_runs.first(), text_style.as_ref()) {
                    (Some(run), _) if auto_ink.first() != Some(&true) => run.color,
                    (None, Some(st)) => st.color,
                    _ => auto,
                };
                let ink = bi.color.unwrap_or(label_ink);
                let mut glyph = bi.icon.clone();
                glyph.fill = ink;
                if (item.flip_h || item.flip_v)
                    && let Some(shape_marker) = marker.take()
                {
                    transform_painted_shapes(&item_painter, shape_marker, &post);
                }
                let icon_marker = ((item.flip_h || item.flip_v) && (rotation != 0.0 || animated))
                    .then(|| item_painter.add(egui::Shape::Noop));
                crate::vector_icon::paint_icon(&item_painter, layout.icon, scale, &glyph, |c| {
                    apply_dim(c, item.dimmed, op)
                });
                if let Some(tm) = icon_marker {
                    transform_painted_shapes(&item_painter, tm, &post.unmirrored_text());
                }
            }
        }
        Visual::Shape {
            shape,
            adjust,
            fill,
            fill_style,
            outline,
            text,
            hover_fill,
            down_fill,
            down_has_fill_style,
            disabled,
            fx: object_fx,
        } => {
            let (effective_fill, solid_override) = resolve_pointer_fill(
                *fill,
                *hover_fill,
                *down_fill,
                *down_has_fill_style,
                *disabled,
                is_hovered,
                is_pressed,
                false,
            );
            let fill_fx = picture_fx::fx_for(
                object_fx.soft_edge,
                object_fx.reflection.as_ref(),
                scale,
                screen_rect.size(),
            )
            .with_3d(
                object_fx.effect_3d.as_ref(),
                screen_rect,
                scale,
                crate::design::paint_quality(painter.ctx()).projected_3d,
            );
            let fill_fx = fill_fx.is_active().then_some(fill_fx);
            let has_fill = (!solid_override && fill_style.is_some()) || effective_fill.a() > 0;
            let visible_outline = outline
                .as_ref()
                .filter(|o| o.color.a() > 0 && o.width.is_finite() && o.width > 0.0);
            for shadow in outer_shadows(item_painter.ctx(), item.shadow.as_ref()) {
                if has_fill {
                    paint_shape_effect(
                        &item_painter,
                        screen_rect,
                        *shape,
                        adjust,
                        shadow.color,
                        (shadow.offset_x * scale, shadow.offset_y * scale),
                        shadow.blur * scale,
                        false,
                        item.dimmed,
                        op,
                    );
                } else if let Some(out) = visible_outline {
                    paint_shape_outline_effect(
                        &item_painter,
                        screen_rect,
                        *shape,
                        adjust,
                        out,
                        scale,
                        shadow.color,
                        (shadow.offset_x * scale, shadow.offset_y * scale),
                        shadow.blur * scale,
                        false,
                        item.dimmed,
                        op,
                    );
                }
            }
            if let Some(glow) = &item.glow {
                if has_fill {
                    paint_shape_effect(
                        &item_painter,
                        screen_rect,
                        *shape,
                        adjust,
                        glow.color,
                        (0.0, 0.0),
                        glow.size * scale,
                        true,
                        item.dimmed,
                        op,
                    );
                } else if let Some(out) = visible_outline {
                    paint_shape_outline_effect(
                        &item_painter,
                        screen_rect,
                        *shape,
                        adjust,
                        out,
                        scale,
                        glow.color,
                        (0.0, 0.0),
                        glow.size * scale,
                        true,
                        item.dimmed,
                        op,
                    );
                }
            }

            let fill_color = apply_dim(effective_fill, item.dimmed, op);
            let mut drawn = false;
            if !solid_override {
                match fill_style {
                    Some(ResolvedFill::Picture {
                        src,
                        tile,
                        cover,
                        tile_scale,
                    }) => {
                        drawn = paint_picture_fill(
                            &item_painter,
                            screen_rect,
                            *shape,
                            adjust,
                            src,
                            *tile,
                            *cover,
                            FULL_UV,
                            *tile_scale,
                            scale,
                            item.dimmed,
                            op,
                            &mut media,
                            None,
                            fill_fx.as_ref(),
                        );
                    }
                    Some(style) => {
                        paint_gradient_fill(
                            &item_painter,
                            screen_rect,
                            *shape,
                            adjust,
                            style,
                            item.dimmed,
                            op,
                            fill_fx.as_ref(),
                        );
                        drawn = true;
                    }
                    None => {}
                }
            }
            if !drawn {
                paint_shape_fx(
                    &item_painter,
                    screen_rect,
                    *shape,
                    adjust,
                    fill_color,
                    fill_fx.as_ref(),
                );
            }
            if has_fill {
                paint_inner_shadows(
                    &item_painter,
                    screen_rect,
                    *shape,
                    adjust,
                    &InnerShadows::new(item.shadow.as_ref(), scale, item.dimmed, op),
                    fill_fx.as_ref(),
                );
            }
            if let Some(outline) = outline {
                let resolved = dimmed_outline(outline, item.dimmed, op);
                paint_outline(&item_painter, screen_rect, *shape, adjust, &resolved, scale);
            }
            if let Some(text) = text
                && !text.runs.is_empty()
            {
                if (item.flip_h || item.flip_v)
                    && let Some(shape_marker) = marker.take()
                {
                    transform_painted_shapes(&item_painter, shape_marker, &post);
                }
                let text_marker = ((item.flip_h || item.flip_v) && (rotation != 0.0 || animated))
                    .then(|| item_painter.add(egui::Shape::Noop));
                let (tx, ty, tw, th) = shape_text_rect(
                    *shape,
                    screen_rect.width() / scale,
                    screen_rect.height() / scale,
                    adjust,
                );
                let text_rect = Rect::from_min_size(
                    pos2(
                        screen_rect.min.x + tx * scale,
                        screen_rect.min.y + ty * scale,
                    ),
                    vec2(tw * scale, th * scale),
                );
                if text_rect.width() > 0.0 && text_rect.height() > 0.0 {
                    // Text may overflow its shape, as it does in PowerPoint.
                    paint_text_with_options(
                        &item_painter,
                        text_rect,
                        scale,
                        &text.runs,
                        &text.paragraphs,
                        &text.align,
                        &text.valign,
                        text.autofit,
                        text.wrap,
                        text.insets,
                        text.direction,
                        text.columns,
                        text.column_gap,
                        item.dimmed,
                        op,
                        theme_text_color,
                    );
                }
                if let Some(tm) = text_marker {
                    transform_painted_shapes(&item_painter, tm, &post.unmirrored_text());
                }
            }
        }
        Visual::Path(path) => {
            let has_fill =
                path.closed && (path.fill_style.is_some() || path.fill.is_some_and(|c| c.a() > 0));
            let has_outline = path
                .outline
                .as_ref()
                .is_some_and(|o| o.color.a() > 0 && o.width.is_finite() && o.width > 0.0);
            if has_fill || has_outline {
                let max_layers = active_max_effect_layers(item_painter.ctx());
                for shadow in outer_shadows(item_painter.ctx(), item.shadow.as_ref()) {
                    for (dx, dy, expansion, alpha) in effect_copies(
                        (shadow.offset_x * scale, shadow.offset_y * scale),
                        shadow.blur * scale,
                        false,
                        max_layers,
                        op,
                    ) {
                        let color = apply_dim(shadow.color, item.dimmed, 1.0)
                            .gamma_multiply(alpha.clamp(0.0, 1.0));
                        let translated = screen_rect.translate(vec2(dx, dy));
                        let (rect, extra_width) = if has_fill {
                            (expand_clamped(translated, expansion), expansion.max(0.0))
                        } else {
                            (translated, expansion)
                        };
                        paint_path_silhouette(
                            &item_painter,
                            rect,
                            scale,
                            path,
                            color,
                            extra_width,
                            has_fill,
                        );
                    }
                }
                if let Some(glow) = &item.glow {
                    for (_, _, expansion, alpha) in
                        effect_copies((0.0, 0.0), glow.size * scale, true, max_layers, op)
                    {
                        let color = apply_dim(glow.color, item.dimmed, 1.0)
                            .gamma_multiply(alpha.clamp(0.0, 1.0));
                        let rect = if has_fill {
                            screen_rect.expand(expansion)
                        } else {
                            screen_rect
                        };
                        paint_path_silhouette(
                            &item_painter,
                            rect,
                            scale,
                            path,
                            color,
                            expansion,
                            has_fill,
                        );
                    }
                }
            }
            paint_path(
                &item_painter,
                screen_rect,
                scale,
                path,
                item.dimmed,
                op,
                &mut media,
                &InnerShadows::new(item.shadow.as_ref(), scale, item.dimmed, op),
            );
            if let Some(text) = &path.text
                && !text.runs.is_empty()
            {
                if (item.flip_h || item.flip_v)
                    && let Some(shape_marker) = marker.take()
                {
                    transform_painted_shapes(&item_painter, shape_marker, &post);
                }
                let text_marker = ((item.flip_h || item.flip_v) && (rotation != 0.0 || animated))
                    .then(|| item_painter.add(egui::Shape::Noop));
                paint_text_with_options(
                    &item_painter,
                    screen_rect.shrink((4.0 * scale).min(screen_rect.width() * 0.25)),
                    scale,
                    &text.runs,
                    &text.paragraphs,
                    &text.align,
                    &text.valign,
                    text.autofit,
                    text.wrap,
                    text.insets,
                    text.direction,
                    text.columns,
                    text.column_gap,
                    item.dimmed,
                    op,
                    theme_text_color,
                );
                if let Some(tm) = text_marker {
                    transform_painted_shapes(&item_painter, tm, &post.unmirrored_text());
                }
            }
        }
        Visual::Icon(icon) => {
            let max_layers = active_max_effect_layers(item_painter.ctx());
            for shadow in outer_shadows(item_painter.ctx(), item.shadow.as_ref()) {
                for (dx, dy, expansion, alpha) in effect_copies(
                    (shadow.offset_x * scale, shadow.offset_y * scale),
                    shadow.blur * scale,
                    false,
                    max_layers,
                    op,
                ) {
                    let color = apply_dim(shadow.color, item.dimmed, 1.0)
                        .gamma_multiply(alpha.clamp(0.0, 1.0));
                    crate::vector_icon::paint_icon_silhouette(
                        &item_painter,
                        screen_rect.translate(vec2(dx, dy)),
                        scale,
                        icon,
                        color,
                        expansion,
                    );
                }
            }
            if let Some(glow) = &item.glow {
                for (_, _, expansion, alpha) in
                    effect_copies((0.0, 0.0), glow.size * scale, true, max_layers, op)
                {
                    let color = apply_dim(glow.color, item.dimmed, 1.0)
                        .gamma_multiply(alpha.clamp(0.0, 1.0));
                    crate::vector_icon::paint_icon_silhouette(
                        &item_painter,
                        screen_rect,
                        scale,
                        icon,
                        color,
                        expansion,
                    );
                }
            }
            crate::vector_icon::paint_icon(&item_painter, screen_rect, scale, icon, |color| {
                apply_dim(color, item.dimmed, op)
            });
        }
        Visual::Table(table) => {
            for shadow in outer_shadows(item_painter.ctx(), item.shadow.as_ref()) {
                paint_shape_effect(
                    &item_painter,
                    screen_rect,
                    ShapeKind::Rectangle,
                    &[],
                    shadow.color,
                    (shadow.offset_x * scale, shadow.offset_y * scale),
                    shadow.blur * scale,
                    false,
                    item.dimmed,
                    op,
                );
            }
            if let Some(glow) = &item.glow {
                paint_shape_effect(
                    &item_painter,
                    screen_rect,
                    ShapeKind::Rectangle,
                    &[],
                    glow.color,
                    (0.0, 0.0),
                    glow.size * scale,
                    true,
                    item.dimmed,
                    op,
                );
            }
            paint_table(
                &item_painter,
                screen_rect,
                scale,
                table,
                item.dimmed,
                op,
                theme_text_color,
                item.show_table_overflow,
            );
            paint_inner_shadows(
                &item_painter,
                screen_rect,
                ShapeKind::Rectangle,
                &[],
                &InnerShadows::new(item.shadow.as_ref(), scale, item.dimmed, op),
                None,
            );
        }
        Visual::Chart(chart) => {
            for shadow in outer_shadows(item_painter.ctx(), item.shadow.as_ref()) {
                paint_shape_effect(
                    &item_painter,
                    screen_rect,
                    ShapeKind::Rectangle,
                    &[],
                    shadow.color,
                    (shadow.offset_x * scale, shadow.offset_y * scale),
                    shadow.blur * scale,
                    false,
                    item.dimmed,
                    op,
                );
            }
            if let Some(glow) = &item.glow {
                paint_shape_effect(
                    &item_painter,
                    screen_rect,
                    ShapeKind::Rectangle,
                    &[],
                    glow.color,
                    (0.0, 0.0),
                    glow.size * scale,
                    true,
                    item.dimmed,
                    op,
                );
            }
            let slide_bg =
                slide_bg_rgba.map(|c| Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a));
            paint_chart(
                &item_painter,
                screen_rect,
                scale,
                chart,
                slide_bg,
                item.dimmed,
                op,
            );
        }
        Visual::Image {
            src,
            alt,
            crop,
            outline,
            shape,
            adjust,
            reflection,
            soft_edge,
            effect_3d,
            frame,
        } => 'image: {
            let (shape_kind, effect_rect) = match frame {
                Some(f) if f.kind == coursecraft_course::FrameKind::GradientRing => {
                    let m = screen_rect.width().min(screen_rect.height());
                    (
                        ShapeKind::Ellipse,
                        Rect::from_center_size(screen_rect.center(), egui::vec2(m, m)),
                    )
                }
                Some(_) => (ShapeKind::Rectangle, screen_rect),
                None => (shape.unwrap_or(ShapeKind::Rectangle), screen_rect),
            };
            let fx = picture_fx::fx_for(*soft_edge, reflection.as_ref(), scale, screen_rect.size())
                .with_3d(
                    effect_3d.as_ref().filter(|_| frame.is_none()),
                    screen_rect,
                    scale,
                    crate::design::paint_quality(painter.ctx()).projected_3d,
                );
            for shadow in outer_shadows(item_painter.ctx(), item.shadow.as_ref()) {
                paint_shape_effect(
                    &item_painter,
                    effect_rect,
                    shape_kind,
                    &[],
                    shadow.color,
                    (shadow.offset_x * scale, shadow.offset_y * scale),
                    shadow.blur * scale,
                    false,
                    item.dimmed,
                    op,
                );
            }
            if let Some(glow) = &item.glow {
                paint_shape_effect(
                    &item_painter,
                    effect_rect,
                    shape_kind,
                    &[],
                    glow.color,
                    (0.0, 0.0),
                    glow.size * scale,
                    true,
                    item.dimmed,
                    op,
                );
            }
            if let Some(frame) = frame {
                paint_framed_image(
                    &item_painter,
                    frame,
                    screen_rect,
                    &FramedImage {
                        src,
                        alt,
                        crop: *crop,
                        outline: outline.as_ref(),
                        shape: *shape,
                        adjust: adjust.as_ref(),
                        reflection: reflection.as_ref(),
                        soft_edge: *soft_edge,
                        dimmed: item.dimmed,
                        opacity: op,
                        scale,
                        accent: theme_accent_color,
                    },
                    &mut media,
                );
                break 'image;
            }
            let mut drawn_texture = false;
            let mut failure_msg = None;
            if let Some(mask_shape) = shape {
                drawn_texture = paint_picture_fill(
                    &item_painter,
                    screen_rect,
                    *mask_shape,
                    &[],
                    src,
                    false,
                    false,
                    crop.unwrap_or(FULL_UV),
                    [1.0, 1.0],
                    scale,
                    item.dimmed,
                    op,
                    &mut media,
                    adjust.as_ref(),
                    Some(&fx),
                );
            } else if let Some((ref mut cache, source)) = media {
                let target_px = image_target_px(screen_rect, painter.pixels_per_point());
                match cache.texture_for_adjusted(
                    painter.ctx(),
                    src,
                    source,
                    target_px,
                    adjust.as_ref(),
                ) {
                    MediaView::Ready { texture, size } => {
                        let tex_size = (size[0] as f32, size[1] as f32);
                        if let Some(dest_rect) = image_dest_rect(screen_rect, tex_size, *crop) {
                            let window = crop.unwrap_or(FULL_UV);
                            let tint = apply_dim(Color32::WHITE, item.dimmed, op);
                            if fx.is_active() {
                                // The picture is fitted into `dest_rect`: tilt and bevel
                                // around the drawn picture, not the object's frame.
                                let fx = if fx.three_d.is_some() {
                                    fx.with_3d(effect_3d.as_ref(), dest_rect, scale, true)
                                } else {
                                    fx
                                };
                                picture_fx::paint_rect_picture(
                                    &item_painter,
                                    texture.id(),
                                    dest_rect,
                                    window,
                                    tint,
                                    &fx,
                                );
                            } else {
                                item_painter.image(texture.id(), dest_rect, window, tint);
                            }
                            drawn_texture = true;
                        }
                    }
                    MediaView::Pending => {}
                    MediaView::Failed(msg) => {
                        failure_msg = Some(msg);
                    }
                }
            }

            if !drawn_texture {
                let label = if failure_msg.is_some() {
                    if !alt.is_empty() {
                        format!("{alt}\nimage failed to load")
                    } else {
                        "image failed to load".to_string()
                    }
                } else if !alt.is_empty() {
                    alt.clone()
                } else {
                    src.clone()
                };

                draw_image_placeholder(&item_painter, screen_rect, scale, &label, item.dimmed, op);
            }
            paint_inner_shadows(
                &item_painter,
                effect_rect,
                shape_kind,
                &[],
                &InnerShadows::new(item.shadow.as_ref(), scale, item.dimmed, op),
                Some(&fx),
            );
            if let Some(outline) = outline {
                let resolved = dimmed_outline(outline, item.dimmed, op);
                paint_outline(
                    &item_painter,
                    screen_rect,
                    shape_kind,
                    &[],
                    &resolved,
                    scale,
                );
            }
        }
        Visual::ImagePlaceholder { label } => {
            draw_image_placeholder(&item_painter, screen_rect, scale, label, item.dimmed, op);
        }
        Visual::Video {
            src: _,
            poster,
            playing,
            held,
            show_placeholder,
            bar_rtl,
            new_window,
            controls,
        } => {
            // Desktop playback: for inline video, draw the newest decoded frame
            // when one exists, with the poster as the fallback. When `new_window`
            // is true, always show the poster (or dark rounded placeholder) with a
            // centred play badge so the learner sees it opens on activation.
            let mut drawn_frame = false;
            if let Some((cache, source)) = media.as_mut() {
                if !*new_window {
                    let object = match &item.hit {
                        Hit::Object(id) => Some(id.clone()),
                        _ => None,
                    };
                    if let Some(object) = &object {
                        source.request_video_width(
                            object,
                            screen_rect.width() * painter.pixels_per_point(),
                        );
                    }
                    if let Some(object) = object
                        && let Some(frame) = source.video_frame(&object)
                        && let Some(view) = cache.video_texture(painter.ctx(), &object, &frame)
                        && let MediaView::Ready { texture, size } = view
                    {
                        let tex_size = (size[0] as f32, size[1] as f32);
                        if let Some(dest_rect) =
                            image_dest_rect(screen_rect, tex_size, item.stretch.then_some(FULL_UV))
                        {
                            let tint = apply_dim(Color32::WHITE, item.dimmed, op);
                            item_painter.image(texture.id(), dest_rect, FULL_UV, tint);
                            drawn_frame = true;
                        }
                    }
                }
                if !drawn_frame && let Some(poster_src) = poster {
                    let target_px = image_target_px(screen_rect, painter.pixels_per_point());
                    if let MediaView::Ready { texture, size } =
                        cache.texture_for(painter.ctx(), poster_src, *source, target_px)
                    {
                        let tex_size = (size[0] as f32, size[1] as f32);
                        if let Some(dest_rect) =
                            image_dest_rect(screen_rect, tex_size, item.stretch.then_some(FULL_UV))
                        {
                            let tint = apply_dim(Color32::WHITE, item.dimmed, op);
                            item_painter.image(texture.id(), dest_rect, FULL_UV, tint);
                            drawn_frame = true;
                        }
                    }
                }
            }
            if !drawn_frame {
                let bg = apply_dim(Color32::from_rgb(0x1A, 0x1A, 0x1A), item.dimmed, op);
                let rounding = if *new_window {
                    CornerRadius::same((6.0 * scale).clamp(0.0, 255.0).round() as u8)
                } else {
                    CornerRadius::ZERO
                };
                item_painter.rect_filled(screen_rect, rounding, bg);
                let border = apply_dim(Color32::from_rgb(0x33, 0x33, 0x33), item.dimmed, op);
                let stroke_w = (1.0 * scale).max(1.0);
                item_painter.rect_stroke(
                    screen_rect,
                    rounding,
                    Stroke::new(stroke_w, border),
                    StrokeKind::Inside,
                );
            }

            // Poster text (on editor canvas) or plain error message if preview decode failed.
            let error_text = if drawn_frame || *new_window {
                None
            } else {
                media.as_ref().and_then(|(_, source)| {
                    if let Hit::Object(id) = &item.hit {
                        source.video_error(id)
                    } else {
                        None
                    }
                })
            };
            let label = if let Some(err) = error_text {
                Some(err.to_owned())
            } else if !drawn_frame && *show_placeholder {
                Some("Video plays in the published course".to_owned())
            } else {
                None
            };

            let bar_reserve =
                if *controls != coursecraft_course::VideoControls::None && !*new_window {
                    crate::video_controls::video_controls_layout(screen_rect, scale)
                        .map_or(0.0, |l| l.bar_rect.height())
                } else {
                    0.0
                };
            let content_rect = Rect::from_min_max(
                screen_rect.min,
                pos2(
                    screen_rect.right(),
                    (screen_rect.bottom() - bar_reserve).max(screen_rect.top()),
                ),
            );
            let center = content_rect.center();
            let play_radius = (24.0 * scale).min(content_rect.height() * 0.25).max(4.0);
            let icon_offset_y = if label.is_some() { 12.0 * scale } else { 0.0 };
            if *new_window || (!*playing && !*held) {
                let icon_center = pos2(center.x, center.y - icon_offset_y);
                let circle_color = apply_dim(
                    Color32::from_rgba_unmultiplied(0, 0, 0, if *new_window { 170 } else { 140 }),
                    item.dimmed,
                    op,
                );
                item_painter.circle_filled(icon_center, play_radius, circle_color);
                if *new_window {
                    let ring_color = apply_dim(Color32::from_white_alpha(200), item.dimmed, op);
                    item_painter.circle_stroke(
                        icon_center,
                        play_radius,
                        Stroke::new((1.5 * scale).max(1.0), ring_color),
                    );
                }

                let tri_size = play_radius * 0.5;
                let tri_points = vec![
                    pos2(center.x - tri_size * 0.5, icon_center.y - tri_size * 0.7),
                    pos2(center.x + tri_size * 0.8, icon_center.y),
                    pos2(center.x - tri_size * 0.5, icon_center.y + tri_size * 0.7),
                ];
                let tri_color = apply_dim(Color32::WHITE, item.dimmed, op);
                item_painter.add(PathShape::convex_polygon(
                    tri_points,
                    tri_color,
                    Stroke::NONE,
                ));
            }

            if let Some(label) = label {
                let font_size = (14.0 * scale).max(1.0);
                let font_id = crate::font::slide_font(item_painter.ctx(), false, false, font_size);
                let text_color = apply_dim(Color32::from_rgb(0xAA, 0xAA, 0xAA), item.dimmed, op);
                let galley = crate::text_layout::layout_with_text_language(
                    &item_painter,
                    label,
                    font_id,
                    text_color,
                    screen_rect.width().max(0.0),
                );
                let text_pos = pos2(
                    center.x - galley.size().x * 0.5,
                    center.y + play_radius + 4.0 * scale - icon_offset_y,
                );
                item_painter.galley(text_pos, galley, text_color);
            }

            if *show_placeholder && *controls == coursecraft_course::VideoControls::Always {
                crate::video_controls::paint_video_bar_preview_rtl(
                    &item_painter,
                    screen_rect,
                    scale,
                    crate::chrome::DEFAULT_BAR_COLOR,
                    crate::chrome::DEFAULT_BAR_TEXT_COLOR,
                    Color32::from_rgb(0x2F, 0x6F, 0xEB),
                    *bar_rtl,
                    match (&media, &item.hit) {
                        (Some((_, source)), Hit::Object(id)) => source.clip_length_ms(id),
                        _ => None,
                    },
                );
            }
        }
        Visual::Web { label } => {
            if web_dom_overlays {
                if item.rect.width() > 0.0 && item.rect.height() > 0.0 {
                    let mut drawn_thumb = false;
                    if let Some((cache, source)) = media.as_mut()
                        && let Hit::Object(object) = &item.hit
                        && let Some(frame) = source.video_frame(object)
                        && let Some(MediaView::Ready { texture, size }) =
                            cache.video_texture(painter.ctx(), object, &frame)
                    {
                        let tex_size = (size[0] as f32, size[1] as f32);
                        if let Some(dest_rect) =
                            image_dest_rect(screen_rect, tex_size, item.stretch.then_some(FULL_UV))
                        {
                            let tint = apply_dim(Color32::WHITE, item.dimmed, op);
                            item_painter.image(texture.id(), dest_rect, FULL_UV, tint);
                            drawn_thumb = true;
                        }
                    }
                    if !drawn_thumb {
                        let bg = theme
                            .and_then(|th| crate::color::parse_color(&th.background))
                            .or_else(|| {
                                slide_bg_rgba
                                    .map(|c| Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a))
                            })
                            .unwrap_or(Color32::WHITE);
                        item_painter.rect_filled(screen_rect, 0.0, apply_dim(bg, item.dimmed, op));
                    }
                }
            } else {
                draw_web_placeholder(&item_painter, screen_rect, scale, label, item.dimmed, op);
            }
        }
        Visual::DrawCard { text } => {
            draw_draw_card(&item_painter, screen_rect, scale, text, item.dimmed, op);
        }
        Visual::Audio { src: _ } => {
            if item.rect.width() <= 0.0 || item.rect.height() <= 0.0 {
                return;
            }
            let bg = apply_dim(Color32::from_rgb(0xE8, 0xEA, 0xED), item.dimmed, op);
            let border = apply_dim(Color32::from_rgb(0xBD, 0xC1, 0xC6), item.dimmed, op);
            let stroke_w = (1.5 * scale).max(1.0);
            let radius = CornerRadius::same((4.0 * scale).clamp(0.0, 255.0).round() as u8);
            item_painter.rect_filled(screen_rect, radius, bg);
            item_painter.rect_stroke(
                screen_rect,
                radius,
                Stroke::new(stroke_w, border),
                StrokeKind::Inside,
            );

            let center = screen_rect.center();
            let icon_color = apply_dim(Color32::from_rgb(0x3C, 0x40, 0x43), item.dimmed, op);
            let sz = (16.0 * scale).max(2.0);

            let body_w = (4.0 * scale).max(1.0);
            let body_h = (6.0 * scale).max(1.0);
            let body_rect = Rect::from_min_size(
                pos2(center.x - sz * 0.4, center.y - body_h * 0.5),
                vec2(body_w, body_h),
            );
            item_painter.rect_filled(body_rect, CornerRadius::ZERO, icon_color);

            let cone_left = center.x - sz * 0.4 + body_w;
            let cone_right = center.x + sz * 0.1;
            let cone_top = center.y - sz * 0.4;
            let cone_bottom = center.y + sz * 0.4;
            let cone_points = vec![
                pos2(cone_left, center.y - body_h * 0.5),
                pos2(cone_right, cone_top),
                pos2(cone_right, cone_bottom),
                pos2(cone_left, center.y + body_h * 0.5),
            ];
            item_painter.add(PathShape::convex_polygon(
                cone_points,
                icon_color,
                Stroke::NONE,
            ));

            let wave_stroke = Stroke::new((1.5 * scale).max(1.0), icon_color);
            let w1_x = center.x + sz * 0.25;
            let w2_x = center.x + sz * 0.45;
            let wave1 = vec![
                pos2(w1_x, center.y - sz * 0.2),
                pos2(w1_x + sz * 0.08, center.y),
                pos2(w1_x, center.y + sz * 0.2),
            ];
            let wave2 = vec![
                pos2(w2_x, center.y - sz * 0.35),
                pos2(w2_x + sz * 0.12, center.y),
                pos2(w2_x, center.y + sz * 0.35),
            ];
            item_painter.add(PathShape::line(wave1, wave_stroke));
            item_painter.add(PathShape::line(wave2, wave_stroke));
        }
        Visual::Lottie {
            src,
            loop_playback,
            speed,
        } => {
            let mut failure: Option<String> = None;
            let mut drawn = false;
            if let Some((ref mut cache, source)) = media {
                let alpha = if item.dimmed { DIM_FACTOR } else { 1.0 } * op;
                match cache.paint_lottie(
                    &item_painter,
                    screen_rect,
                    src,
                    source,
                    (item.media_time_ms, *speed, *loop_playback),
                    alpha,
                ) {
                    Ok(()) => drawn = true,
                    Err(msg) => failure = msg,
                }
            }
            if !drawn {
                let label = match failure {
                    Some(message) => format!("Lottie failed to load\n{message}"),
                    None => format!("Lottie\n{src}"),
                };
                draw_image_placeholder(&item_painter, screen_rect, scale, &label, item.dimmed, op);
            }
        }
        Visual::Prompt { text, style } => {
            let font_id = crate::font::question_label_font(
                item_painter.ctx(),
                theme,
                style.as_ref(),
                true,
                scale,
            );
            let color = style
                .as_ref()
                .and_then(|s| crate::color::parse_color(&s.color))
                .unwrap_or(theme_text_color);
            let text_color = apply_dim(color, item.dimmed, op);
            let mut bounds = screen_rect;
            if let Some(i) = style.as_ref().and_then(|s| s.insets) {
                let sanitize = |v: f32| {
                    if v.is_finite() {
                        v.clamp(0.0, 200.0)
                    } else {
                        0.0
                    }
                };
                let safe_scale = if scale.is_finite() && scale > 0.0 {
                    scale
                } else {
                    1.0
                };
                bounds.min.x =
                    (bounds.min.x + sanitize(i.left) * safe_scale).min(screen_rect.max.x);
                bounds.min.y = (bounds.min.y + sanitize(i.top) * safe_scale).min(screen_rect.max.y);
                bounds.max.x = (bounds.max.x - sanitize(i.right) * safe_scale).max(bounds.min.x);
                bounds.max.y = (bounds.max.y - sanitize(i.bottom) * safe_scale).max(bounds.min.y);
            }
            crate::font::ensure_family_coverage(item_painter.ctx(), &font_id.family, text);
            let mut job = egui::text::LayoutJob::simple(
                text.clone(),
                font_id,
                text_color,
                bounds.width().max(0.0),
            );
            job.language = crate::text_layout::text_language(item_painter.ctx());
            let mut pos = bounds.min;
            if let Some(s) = style {
                match s.align {
                    coursecraft_course::Align::Right => {
                        job.halign = egui::Align::RIGHT;
                        pos.x = bounds.right();
                    }
                    coursecraft_course::Align::Center => {
                        job.halign = egui::Align::Center;
                        pos.x = bounds.center().x;
                    }
                    coursecraft_course::Align::Justify => job.justify = true,
                    _ => {}
                }
            }
            let galley = item_painter.layout_job(job);
            if let Some(s) = style {
                let free = (bounds.height() - galley.size().y).max(0.0);
                pos.y += match s.valign {
                    coursecraft_course::VAlign::Middle => free * 0.5,
                    coursecraft_course::VAlign::Bottom => free,
                    _ => 0.0,
                };
            }
            item_painter.galley(pos, galley, text_color);
        }
        Visual::ChoiceRow {
            ring: Some(ring),
            selected,
            mark,
            ..
        } => {
            if *ring && *selected {
                let color = apply_dim(theme_accent_color, item.dimmed, op);
                controls::paint_pick_ring(&item_painter, screen_rect, scale, color);
            }
            paint_review_outline(&item_painter, screen_rect, scale, *mark, item.dimmed, op);
            paint_review_mark(&item_painter, screen_rect, scale, *mark, item.dimmed, op);
        }
        Visual::ChoiceRow {
            state,
            object_backed,
            answer_style,
            text,
            multiple,
            selected,
            picture_inset,
            mark,
            ring: None,
        } => {
            let active = !*object_backed && *state != crate::compose::RowState::default();
            let row = question_row_colors(theme, *state, item.dimmed, op);
            if active {
                controls::paint_question_box(&item_painter, screen_rect, scale, row, None);
                if *selected {
                    controls::paint_selection_bar(&item_painter, screen_rect, scale, row.border);
                }
            }
            let marker_size = 20.0 * scale;
            let marker_x = screen_rect.min.x + 12.0 * scale;
            let marker_center = pos2(marker_x + marker_size * 0.5, screen_rect.center().y);
            let active_color = if active {
                row.border
            } else {
                apply_dim(theme_accent_color, item.dimmed, op)
            };
            let border_color = if active {
                row.border
            } else {
                apply_dim(Color32::from_rgb(0x5A, 0x5A, 0x5A), item.dimmed, op)
            };
            let unselected_bg = if active {
                row.fill
            } else {
                apply_dim(Color32::WHITE, item.dimmed, op)
            };
            let stroke_w = (2.0 * scale).max(1.0);

            if *multiple {
                let marker_rect =
                    Rect::from_center_size(marker_center, vec2(marker_size, marker_size));
                let radius = (2.0 * scale).clamp(0.0, 255.0).round() as u8;
                if *selected {
                    item_painter.rect_filled(marker_rect, CornerRadius::same(radius), active_color);
                    if active {
                        item_painter.add(egui::Shape::line(
                            vec![
                                marker_center + vec2(-6.0, 0.0) * scale,
                                marker_center + vec2(-2.0, 4.0) * scale,
                                marker_center + vec2(6.0, -5.0) * scale,
                            ],
                            Stroke::new((2.5 * scale).max(1.0), row.indicator),
                        ));
                    }
                } else {
                    item_painter.rect_filled(
                        marker_rect,
                        CornerRadius::same(radius),
                        unselected_bg,
                    );
                    item_painter.rect_stroke(
                        marker_rect,
                        CornerRadius::same(radius),
                        Stroke::new(stroke_w, border_color),
                        StrokeKind::Inside,
                    );
                }
            } else {
                let radius = marker_size * 0.5;
                if *selected {
                    item_painter.circle_filled(marker_center, radius, active_color);
                    if active {
                        item_painter.circle_filled(marker_center, radius * 0.45, row.indicator);
                    }
                } else {
                    item_painter.circle_filled(marker_center, radius, unselected_bg);
                    item_painter.circle_stroke(
                        marker_center,
                        radius,
                        Stroke::new(stroke_w, border_color),
                    );
                }
            }

            let text_start_x = screen_rect.min.x + 44.0 * scale;
            let available_text_w =
                (screen_rect.max.x - text_start_x - picture_inset.max(0.0) * scale).max(0.0);
            let color = answer_style
                .as_ref()
                .and_then(|s| crate::color::parse_color(&s.color))
                .unwrap_or(theme_text_color);
            let text_color = if active {
                row.text
            } else {
                apply_dim(color, item.dimmed, op)
            };
            let font_id = crate::font::question_label_font(
                item_painter.ctx(),
                theme,
                answer_style.as_ref(),
                false,
                scale,
            );
            let galley = crate::text_layout::layout_with_text_language(
                &item_painter,
                text.clone(),
                font_id,
                text_color,
                available_text_w,
            );
            let text_pos = pos2(text_start_x, screen_rect.center().y - galley.size().y * 0.5);
            item_painter.galley(text_pos, galley, text_color);
            paint_review_outline(&item_painter, screen_rect, scale, *mark, item.dimmed, op);
            paint_review_mark(&item_painter, screen_rect, scale, *mark, item.dimmed, op);
        }
        Visual::RegionOutline { ellipse } => {
            let color = apply_dim(
                crate::design::palette(item_painter.ctx()).success,
                item.dimmed,
                op,
            );
            let stroke = Stroke::new((3.0 * scale).max(1.0), color);
            if *ellipse {
                let center = screen_rect.center();
                let points = crate::arc_with_detail(
                    center.x,
                    center.y,
                    screen_rect.width() * 0.5,
                    screen_rect.height() * 0.5,
                    0.0,
                    std::f32::consts::TAU,
                    item_painter.pixels_per_point(),
                );
                item_painter.add(egui::Shape::closed_line(
                    points.into_iter().map(|(x, y)| pos2(x, y)).collect(),
                    stroke,
                ));
            } else {
                item_painter.rect_stroke(
                    screen_rect,
                    CornerRadius::ZERO,
                    stroke,
                    StrokeKind::Inside,
                );
            }
        }
        Visual::HotspotMarker => {
            let center = t.to_screen_pos(shifted_item_rect.center());
            let radius = (12.0 * scale).max(1.0);
            let ring = (2.0 * scale).max(1.0);
            let fill = apply_dim(theme_accent_color, item.dimmed, op);
            let ring_color = apply_dim(Color32::WHITE, item.dimmed, op);
            item_painter.circle_filled(center, radius, fill);
            item_painter.circle_stroke(center, radius, Stroke::new(ring, ring_color));
        }
        visual @ (Visual::FillIn { .. }
        | Visual::SequenceRow { .. }
        | Visual::SequenceButton { .. }
        | Visual::WordBankText { .. }
        | Visual::WordBankBlank { .. }
        | Visual::WordBankWord { .. }
        | Visual::MatchRow { .. }
        | Visual::CorrectAnswer { .. }) => {
            paint_answer_visual(
                &item_painter,
                visual,
                screen_rect,
                scale,
                item.dimmed,
                op,
                theme,
                (theme_text_color, theme_accent_color),
            );
        }
        visual @ (Visual::TextEntry { .. }
        | Visual::Slider { .. }
        | Visual::Dial { .. }
        | Visual::Checkbox { .. }
        | Visual::RadioGroup { .. }) => {
            paint_input_visual(
                &item_painter,
                visual,
                screen_rect,
                scale,
                item.dimmed,
                op,
                theme,
                (theme_text_color, theme_accent_color),
            );
        }
        Visual::Marker {
            icon, color, pulse, ..
        } => {
            paint_marker_dot(
                &item_painter,
                screen_rect,
                scale,
                *icon,
                *color,
                *pulse,
                item.dimmed,
                op,
            );
            if let Some(marker) = marker.take() {
                transform_painted_shapes(&item_painter, marker, &post);
            }
        }
        Visual::ScrollPanel {
            content_height,
            bar,
            authoring,
            thumb,
            ..
        } => {
            paint_scroll_panel(
                &item_painter,
                screen_rect,
                scale,
                *content_height,
                *bar,
                *authoring,
                // The panel item takes the wheel and drag; its scrollbar copy (no hit)
                // draws the thumb, so the thumb is painted once and above its children.
                thumb
                    .filter(|_| item.hit == Hit::None)
                    .map(|thumb| t.to_screen_rect(thumb.translate(vec2(offset.0, offset.1)))),
                item.dimmed,
                op,
                theme_text_color,
            );
        }
        Visual::Timer {
            runs,
            align,
            valign,
            format,
            authoring,
        } => {
            paint_timer(
                &item_painter,
                screen_rect,
                scale,
                runs,
                align,
                valign,
                *format,
                *authoring,
                item.dimmed,
                op,
                theme_text_color,
            );
        }
        Visual::ProgressMeter {
            fraction,
            style,
            show_value,
            percent,
        } => {
            paint_progress_meter(
                &item_painter,
                screen_rect,
                scale,
                *fraction,
                *style,
                *show_value,
                *percent,
                item.dimmed,
                op,
                theme_accent_color,
                theme_text_color,
            );
        }
        Visual::Spotlight { sample, slide, .. } => {
            // Built in slide units, so the anti-aliasing fringe is one physical pixel.
            let pixels_per_unit = item_painter.pixels_per_point() * scale;
            let mut mesh = crate::spotlight::veil_mesh(sample, *slide, pixels_per_unit);
            let shift = vec2(offset.0, offset.1);
            for v in &mut mesh.vertices {
                v.pos = t.to_screen_pos(v.pos + shift);
                if op < 1.0 {
                    v.color = v.color.gamma_multiply(op.clamp(0.0, 1.0));
                }
            }
            if !mesh.is_empty() {
                item_painter.add(egui::Shape::mesh(mesh));
            }
        }
        Visual::Hotspot {
            shape,
            points,
            label,
            authoring,
        } => {
            if *authoring {
                shapes::paint_hotspot_shape(
                    &item_painter,
                    screen_rect,
                    scale,
                    *shape,
                    points,
                    item.dimmed,
                    op,
                );
                if (item.flip_h || item.flip_v)
                    && let Some(shape_marker) = marker.take()
                {
                    transform_painted_shapes(&item_painter, shape_marker, &post);
                }
                let text_marker = ((item.flip_h || item.flip_v) && (rotation != 0.0 || animated))
                    .then(|| item_painter.add(egui::Shape::Noop));
                shapes::paint_hotspot_label(
                    &item_painter,
                    screen_rect,
                    scale,
                    label,
                    item.dimmed,
                    op,
                );
                if let Some(tm) = text_marker {
                    transform_painted_shapes(&item_painter, tm, &post.unmirrored_text());
                }
            }
        }
        Visual::DialogScrim { color } => {
            item_painter.rect_filled(
                screen_rect,
                CornerRadius::ZERO,
                apply_dim(*color, item.dimmed, op),
            );
        }
    }

    if let Some(mark) = item.mark {
        paint_drag_mark(&item_painter, screen_rect, scale, mark, item.dimmed, op);
    }

    if let Some(marker) = marker {
        transform_painted_shapes(&item_painter, marker, &post);
    }
}

/// Paint slide background and draw items through a [`SlideTransform`].
///
/// Fills the slide background with `slide_bg` or `theme.background` (defaulting to white),
/// clips items to the slide rect, and applies hover and down visuals to the item matching
/// `highlight`. Dimmed items are drawn at 35% opacity. Images with no crop are drawn
/// aspect-fit and centred in their frame; a cropped image fills its frame with the kept
/// part of the texture. Either uses a fallback placeholder when `media` cannot supply
/// the picture.
pub fn paint(
    painter: &Painter,
    t: &SlideTransform,
    items: &[DrawItem],
    highlight: Highlight,
    media: Option<(&mut MediaCache, &dyn MediaSource)>,
    theme: Option<&Theme>,
    slide_bg: Option<&Color>,
) {
    paint_with_clip(
        painter,
        t,
        items,
        highlight,
        media,
        theme,
        slide_bg,
        PaintClip::Slide,
    );
}

/// Paint the slide background and items with the requested item clipping boundary.
#[allow(clippy::too_many_arguments)]
pub fn paint_with_clip(
    painter: &Painter,
    t: &SlideTransform,
    items: &[DrawItem],
    highlight: Highlight,
    mut media: Option<(&mut MediaCache, &dyn MediaSource)>,
    theme: Option<&Theme>,
    slide_bg: Option<&Color>,
    clip: PaintClip,
) {
    // The static entry point always shows an animation's first frame. The
    // player and preview paint through `paint_items` with a clock instead.
    if let Some((cache, _)) = media.as_mut() {
        cache.set_animation_time(None);
    }
    paint_background(painter, t, theme, slide_bg, (0.0, 0.0));
    paint_items_with_clip(
        painter,
        t,
        items,
        highlight,
        media,
        theme,
        slide_bg,
        (0.0, 0.0),
        clip,
    );
}

/// The runs a button label draws: the state's rich runs when it has any,
/// otherwise the plain label in the button's text style.
fn button_label_runs(
    label: &str,
    state_runs: &[ResolvedTextRun],
    style: Option<&crate::ResolvedButtonTextStyle>,
) -> Vec<ResolvedTextRun> {
    if !state_runs.is_empty() {
        return state_runs.to_vec();
    }
    let Some(st) = style else {
        return Vec::new();
    };
    vec![ResolvedTextRun {
        text: label.to_owned(),
        size: st.size,
        color: st.color,
        bold: st.bold,
        weight: st.weight,
        italic: st.italic,
        underline: st.underline,
        strikethrough: st.strikethrough,
        baseline: st.baseline,
        letter_spacing: st.letter_spacing,
        font: Some(st.font.clone()),
        link: None,
        highlight: None,
        shadow: false,
        caps: st.caps,
        underline_style: st.underline_style,
        underline_color: st.underline_color,
    }]
}

/// The ink an unstyled button label gets over `fill` (the hover or down fill
/// when it applies) and the slide background.
fn button_auto_ink(fill: Color32, slide_bg: Option<coursecraft_course::Rgba>) -> Color32 {
    let [r, g, b, a] = fill.to_srgba_unmultiplied();
    let c =
        coursecraft_course::button_label_color(coursecraft_course::Rgba { r, g, b, a }, slide_bg);
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

/// Give the runs flagged in `auto_ink` the automatic ink color.
fn apply_button_auto_ink(runs: &mut [ResolvedTextRun], auto_ink: &[bool], ink: Color32) {
    for (run, auto) in runs.iter_mut().zip(auto_ink) {
        if *auto {
            run.color = ink;
        }
    }
}

type ButtonTextLayout = (
    coursecraft_course::Align,
    coursecraft_course::VAlign,
    bool,
    Option<coursecraft_course::TextInsets>,
    coursecraft_course::TextDirection,
);

/// Align, vertical align, wrap, insets and direction for a button label.
/// An unstyled button centers its label and wraps.
fn button_text_layout(style: Option<&crate::ResolvedButtonTextStyle>) -> ButtonTextLayout {
    style.map_or(
        (
            coursecraft_course::Align::Center,
            coursecraft_course::VAlign::Middle,
            true,
            None,
            coursecraft_course::TextDirection::Horizontal,
        ),
        |st| (st.align, st.valign, st.wrap, st.insets, st.direction),
    )
}

#[cfg(test)]
mod button_ink_tests {
    use super::*;

    fn white_bg() -> Option<coursecraft_course::Rgba> {
        Some(coursecraft_course::Rgba {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        })
    }

    #[test]
    fn transparent_fill_on_a_light_slide_gets_dark_ink() {
        let ink = button_auto_ink(Color32::TRANSPARENT, white_bg());
        assert!(ink.r() < 0x80, "{ink:?}");
    }

    #[test]
    fn ink_follows_the_hover_fill() {
        let light = button_auto_ink(Color32::from_rgb(0xFF, 0xFF, 0x00), white_bg());
        let dark = button_auto_ink(Color32::from_rgb(0x00, 0x00, 0x30), white_bg());
        assert!(light.r() < 0x80, "{light:?}");
        assert!(dark.r() > 0x80, "{dark:?}");
    }

    #[test]
    fn only_flagged_runs_are_recolored() {
        let run = |c: Color32| ResolvedTextRun {
            text: "x".into(),
            size: 20.0,
            color: c,
            bold: false,
            weight: None,
            italic: false,
            underline: false,
            strikethrough: false,
            baseline: coursecraft_course::Baseline::Normal,
            letter_spacing: 0.0,
            font: None,
            link: None,
            highlight: None,
            shadow: false,
            caps: coursecraft_course::TextCaps::None,
            underline_style: None,
            underline_color: None,
        };
        let mut runs = vec![run(Color32::WHITE), run(Color32::RED)];
        apply_button_auto_ink(&mut runs, &[true, false], Color32::BLACK);
        assert_eq!(runs[0].color, Color32::BLACK);
        assert_eq!(runs[1].color, Color32::RED);
    }
}

#[cfg(test)]
mod marker_card_tests {
    use super::controls::{marker_card_colors, paint_progress_meter};
    use super::effects::effect_copies;
    use super::shapes::{
        MAX_PATTERN_TILES, PatternTileCache, pattern_tile_cache_id, pattern_tile_texture,
    };
    use super::*;
    use coursecraft_course::MeterStyle;

    #[test]
    fn a_fading_shadow_covers_the_square_of_its_object_opacity() {
        let coverage = |opacity: f32| {
            1.0 - effect_copies((4.0, 4.0), 8.0, false, 8, opacity)
                .iter()
                .fold(1.0, |rest, c| rest * (1.0 - c.3))
        };
        assert!((coverage(1.0) - 0.9).abs() < 1e-3);
        assert!(
            (coverage(0.5) - 0.9 * 0.25).abs() < 1e-3,
            "{}",
            coverage(0.5)
        );
        assert!(coverage(0.0).abs() < 1e-6);
        let sharp = effect_copies((4.0, 4.0), 0.0, false, 8, 0.5);
        assert_eq!(sharp.len(), 1);
        assert!((sharp[0].3 - 0.25).abs() < 1e-6);
    }

    #[test]
    fn marker_card_contrasts_with_the_course_text_colour() {
        let (light_fill, _) = marker_card_colors(Color32::from_rgb(0x1A, 0x1A, 0x1A));
        assert_eq!(light_fill, Color32::WHITE);
        let (dark_fill, _) = marker_card_colors(Color32::from_rgb(0xF0, 0xF0, 0xF0));
        assert!(dark_fill.r() < 80, "{dark_fill:?}");
    }

    #[test]
    fn ring_progress_meter_in_tiny_and_zero_rect_does_not_panic() {
        let ctx = egui::Context::default();
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let painter = ui.painter();
            for size in [vec2(1.0, 1.0), vec2(0.0, 0.0), vec2(-2.0, 4.0)] {
                paint_progress_meter(
                    painter,
                    Rect::from_min_size(pos2(0.0, 0.0), size),
                    1.0,
                    0.5,
                    MeterStyle::Ring,
                    true,
                    50,
                    false,
                    1.0,
                    Color32::BLUE,
                    Color32::BLACK,
                );
            }
        });
        out.drop_without_applying_deltas();
    }

    #[test]
    fn m54_i18_pattern_tile_cache_is_bounded() {
        let ctx = egui::Context::default();
        for i in 0..50u8 {
            let fg = Color32::from_rgb(i, i.wrapping_mul(3), 10);
            let bg = Color32::from_rgb(255 - i, 20, 30);
            let _ = pattern_tile_texture(&ctx, "dotGrid", fg, bg);
        }
        let count = ctx.data(|d| {
            d.get_temp::<PatternTileCache>(pattern_tile_cache_id())
                .map_or(0, |c| c.entries.len())
        });
        assert!(
            count <= MAX_PATTERN_TILES,
            "pattern tile cache grew to {count}, exceeding MAX_PATTERN_TILES ({MAX_PATTERN_TILES})"
        );
        assert_eq!(count, MAX_PATTERN_TILES);
    }
}

/// The parts of a picture a frame needs to draw it.
struct FramedImage<'a> {
    src: &'a str,
    alt: &'a str,
    crop: Option<Rect>,
    outline: Option<&'a ResolvedOutline>,
    shape: Option<ShapeKind>,
    adjust: Option<&'a crate::picture_adjust::PixelAdjust>,
    reflection: Option<&'a coursecraft_course::Reflection>,
    soft_edge: Option<f32>,
    dimmed: bool,
    opacity: f32,
    scale: f32,
    accent: Color32,
}

/// Paint a picture inside a designer frame: the frame behind, the picture (with its
/// shape, adjustments, soft edge and reflection) in the content rectangle, the frame in front.
fn paint_framed_image(
    painter: &Painter,
    frame: &crate::compose::ResolvedFrame,
    screen_rect: Rect,
    img: &FramedImage<'_>,
    media: &mut Option<(&mut MediaCache, &dyn MediaSource)>,
) {
    let framer = frames::FramePainter::new(
        painter,
        frame,
        screen_rect,
        img.accent,
        img.dimmed,
        img.opacity,
    );
    let content = framer.content();
    let user = img
        .shape
        .and_then(|kind| shapes::screen_contours(content, kind, &[], painter.pixels_per_point()));
    let mask = framer.mask(user);
    framer.behind(&mask);
    let fx = picture_fx::fx_for(img.soft_edge, img.reflection, img.scale, content.size());
    // A stretched picture carries the whole source as its crop window: it fills
    // the opening squeezed, never cover-cropped. Any other window (none, or a
    // kept crop) cover-crops to the opening as before.
    let stretch = img.crop == Some(crate::compose::WHOLE_SOURCE);
    let drawn = shapes::paint_picture_contours(
        painter,
        content,
        &mask,
        img.src,
        false,
        !stretch,
        img.crop.unwrap_or(FULL_UV),
        [1.0, 1.0],
        img.scale,
        img.dimmed,
        img.opacity,
        media,
        img.adjust,
        Some(&fx),
    );
    if !drawn {
        let label = if img.alt.is_empty() {
            img.src.to_string()
        } else {
            img.alt.to_string()
        };
        draw_image_placeholder(painter, content, img.scale, &label, img.dimmed, img.opacity);
    }
    framer.front(&mask);
    if let Some(outline) = img.outline {
        let resolved = dimmed_outline(outline, img.dimmed, img.opacity);
        paint_outline(
            painter,
            content,
            img.shape.unwrap_or(ShapeKind::Rectangle),
            &[],
            &resolved,
            img.scale,
        );
    }
}

#[cfg(test)]
mod effect_margin_tests {
    use super::*;
    use crate::compose::compose;
    use coursecraft_course::Course;
    use coursecraft_logic::{Input, Player};
    use serde_json::json;

    fn item_margin(kind: serde_json::Value, w: f64) -> (f32, crate::compose::DrawItem) {
        let course = Course::from_json(
            &json!({
                "schema_version": 1, "id": "m", "title": "M",
                "slide_size": { "w": 1280, "h": 720 },
                "scenes": [{ "id": "s", "title": "S", "slides": [{
                    "id": "slide1", "title": "S", "duration_ms": 3000,
                    "objects": [{ "id": "o", "kind": kind,
                        "frame": { "x": 400, "y": 300, "w": w, "h": w } }]
                }] }]
            })
            .to_string(),
        )
        .expect("course");
        let mut player = Player::new(&course).expect("player");
        player.handle(&Input::Start);
        let item = compose(&player).pop().expect("item");
        (effect_margin(&item, 1.0), item)
    }

    #[test]
    fn a_small_deep_tilted_shape_has_a_margin_covering_its_projected_overhang() {
        let effect = json!({ "rot_x": 80, "rot_y": 80, "perspective": 100, "depth": 200 });
        let kind = json!({ "type": "shape", "shape": "rectangle", "fill": "#C82828",
                           "effect_3d": effect });
        let (margin, item) = item_margin(kind, 20.0);
        let e: coursecraft_course::Effect3d = serde_json::from_value(effect).expect("effect");
        let proj = three_d::Projection3d::new(&e, item.rect, 1.0).expect("projection");
        let mut overhang = 0.0_f32;
        for z in [0.0, -e.depth] {
            for (x, y) in [
                (item.rect.min.x, item.rect.min.y),
                (item.rect.max.x, item.rect.min.y),
                (item.rect.min.x, item.rect.max.y),
                (item.rect.max.x, item.rect.max.y),
            ] {
                let p = proj.project(x, y, z);
                let out = (item.rect.min.x - p.x)
                    .max(p.x - item.rect.max.x)
                    .max(item.rect.min.y - p.y)
                    .max(p.y - item.rect.max.y);
                overhang = overhang.max(out);
            }
        }
        assert!(margin >= overhang, "margin {margin} < overhang {overhang}");
    }

    #[test]
    fn a_reflection_and_a_3d_look_add_their_margins() {
        let effect = json!({ "rot_x": 40, "depth": 20 });
        let shape = |extra: serde_json::Value| {
            let mut kind = json!({ "type": "shape", "shape": "rectangle", "fill": "#C82828" });
            for (k, v) in extra.as_object().expect("object") {
                kind[k] = v.clone();
            }
            item_margin(kind, 100.0).0
        };
        let only_3d = shape(json!({ "effect_3d": effect }));
        let only_reflection = shape(json!({ "reflection": { "size": 0.5 } }));
        let both = shape(json!({ "effect_3d": effect, "reflection": { "size": 0.5 } }));
        assert!(only_3d > 0.0 && only_reflection > 0.0);
        assert!((both - (only_3d + only_reflection)).abs() < 1e-3, "{both}");
    }
}
