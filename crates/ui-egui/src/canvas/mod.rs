//! Canvas center view: slide display, selection, outline, handles, zoom, and layer pills.

mod drag_handles;
mod hit_test;
mod inline_edit;
mod overlays;
mod path_edit;
pub(crate) mod question_items;

pub use drag_handles::{CanvasDrag, DragOp, PlacementDrag, ResizeHandle};
#[allow(unused_imports)]
pub(crate) use drag_handles::{
    CropDrag, CropXform, apply_rotate_preview, insert_text_box_at_pointer_or_center,
    place_media_now,
};
#[cfg(test)]
pub(crate) use drag_handles::{rotated_resize_for_test, shift_resize_for_test};
#[cfg(test)]
pub(crate) use hit_test::world_to_extra_frame;
#[allow(unused_imports)]
pub(crate) use hit_test::{
    HANDLE_HIT_PX, discard_blank_fresh_before_commands, extend_table_cells, handle_cursor,
    pick_state_extra, settle_fresh_placeholder, state_extra_world_geometry, table_cell_slide_rect,
};
pub use inline_edit::InlineEdit;
#[allow(unused_imports)]
pub(crate) use inline_edit::{
    apply_inline_edit_style_shortcut, commit_inline_edit, inline_edit_frame,
    inline_edit_slide_rect, inline_edit_visuals, start_inline_edit,
};
#[cfg(test)]
pub(crate) use inline_edit::{
    inline_button_label_color_for_test, inline_button_style_for_test, inline_measure_count,
    update_inline_edit_buffer,
};
#[cfg(test)]
pub(crate) use overlays::{
    clamp_dimension_pill_origin, draw_dimension_pill, placeholder_prompt_placement,
    placeholder_prompt_style,
};
pub use path_edit::{
    DrawSession, PathEdit, delete_selected_path_point, path_points_editable, start_path_edit,
};

use self::drag_handles::{
    crop_input, finite_pos, process_active_drag, process_placement_drag, start_drag_if_pressed,
};
use self::hit_test::{
    handle_canvas_click, handle_canvas_double_click, handle_canvas_secondary_click,
    show_canvas_context_menu,
};
use self::inline_edit::{
    apply_inline_edit_live_rect, draw_inline_edit, enter_edits_selection, hide_edited_text,
    sync_inline_edit_live_rect_before_paint,
};
use self::overlays::{
    draw_connector_sites, draw_crop_overlay, draw_draw_preview, draw_empty_slide_hint,
    draw_handles_and_outline, draw_hotspot_regions, draw_marquee, draw_placeholder_choice,
    draw_placeholder_hints, draw_placement_preview, draw_snap_guides, draw_spotlight_outlines,
    show_edit_state_banner, show_layer_bar,
};
use self::path_edit::process_draw_tool;
use crate::{Editor, PlacementTool};
use coursecraft_course::{Course, QuestionKind};
use coursecraft_render::{
    DrawItem, Highlight, Hit, PaintClip, SlideTransform, Visual, paint, paint_with_clip,
};
use egui::{
    Align2, Area, Color32, CornerRadius, CursorIcon, FontId, Id, Rect, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, pos2, vec2,
};

/// Zoom level for the canvas display.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum ZoomLevel {
    #[default]
    Fit,
    Percent50,
    Percent75,
    Percent100,
    Percent150,
    Percent200,
    /// Any other scale, reached by pinching.
    Custom(f32),
}

/// The closest a pinch can zoom out and in.
const PINCH_ZOOM_RANGE: (f32, f32) = (0.25, 4.0);

impl ZoomLevel {
    pub const ALL: [ZoomLevel; 6] = [
        ZoomLevel::Fit,
        ZoomLevel::Percent50,
        ZoomLevel::Percent75,
        ZoomLevel::Percent100,
        ZoomLevel::Percent150,
        ZoomLevel::Percent200,
    ];

    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Fit => crate::tl!("Fit").to_owned(),
            Self::Percent50 => "50%".to_owned(),
            Self::Percent75 => "75%".to_owned(),
            Self::Percent100 => "100%".to_owned(),
            Self::Percent150 => "150%".to_owned(),
            Self::Percent200 => "200%".to_owned(),
            Self::Custom(scale) => format!("{:.0}%", scale * 100.0),
        }
    }

    #[must_use]
    pub fn fixed_scale(&self) -> Option<f32> {
        match self {
            Self::Fit => None,
            Self::Percent50 => Some(0.5),
            Self::Percent75 => Some(0.75),
            Self::Percent100 => Some(1.0),
            Self::Percent150 => Some(1.5),
            Self::Percent200 => Some(2.0),
            Self::Custom(scale) => Some(*scale),
        }
    }

    /// One step in. From `Fit` the step starts at the scale `Fit` shows now
    /// (`fit_scale`): the next preset above it, so zooming in never zooms out.
    #[must_use]
    pub fn zoom_in_at(&self, fit_scale: Option<f32>) -> Self {
        match (self, fit_scale) {
            (Self::Fit, Some(fit)) if fit.is_finite() && fit > 0.0 => Self::ALL
                .into_iter()
                .find(|level| {
                    level
                        .fixed_scale()
                        .is_some_and(|preset| preset > fit + 0.001)
                })
                .unwrap_or_else(|| {
                    // Past the largest preset: step by a half, up to the pinch limit.
                    let next = (fit * 1.5).min(PINCH_ZOOM_RANGE.1);
                    if next > fit + 0.001 {
                        Self::Custom(next)
                    } else {
                        Self::Fit
                    }
                }),
            _ => self.zoom_in(),
        }
    }

    /// One step out. From `Fit` the next preset below the scale `Fit` shows now.
    #[must_use]
    pub fn zoom_out_at(&self, fit_scale: Option<f32>) -> Self {
        match (self, fit_scale) {
            (Self::Fit, Some(fit)) if fit.is_finite() && fit > 0.0 => Self::ALL
                .into_iter()
                .rev()
                .find(|level| {
                    level
                        .fixed_scale()
                        .is_some_and(|preset| preset < fit - 0.001)
                })
                .unwrap_or_else(|| {
                    // Below the smallest preset: step by a third, down to the pinch limit.
                    let next = (fit / 1.5).max(PINCH_ZOOM_RANGE.0);
                    if next < fit - 0.001 {
                        Self::Custom(next)
                    } else {
                        Self::Fit
                    }
                }),
            _ => self.zoom_out(),
        }
    }

    #[must_use]
    pub fn zoom_in(&self) -> Self {
        match self {
            Self::Fit => Self::Percent100,
            Self::Percent50 => Self::Percent75,
            Self::Percent75 => Self::Percent100,
            Self::Percent100 => Self::Percent150,
            Self::Percent150 => Self::Percent200,
            Self::Percent200 => Self::Percent200,
            Self::Custom(scale) => Self::ALL
                .into_iter()
                .find(|level| level.fixed_scale().is_some_and(|preset| preset > *scale))
                .unwrap_or(*self),
        }
    }

    #[must_use]
    pub fn zoom_out(&self) -> Self {
        match self {
            Self::Fit => Self::Percent75,
            Self::Percent50 => Self::Percent50,
            Self::Percent75 => Self::Percent50,
            Self::Percent100 => Self::Percent75,
            Self::Percent150 => Self::Percent100,
            Self::Percent200 => Self::Percent150,
            Self::Custom(scale) => Self::ALL
                .into_iter()
                .rev()
                .find(|level| level.fixed_scale().is_some_and(|preset| preset < *scale))
                .unwrap_or(*self),
        }
    }
}

/// Minimum height of the dedicated layer bar above the canvas scroll area
/// (26 px row + 4 px top and bottom padding).
pub const LAYER_BAR_MIN_H: f32 = 34.0;

/// Return the canvas rect within the central panel area, below the single-row layer bar.
#[must_use]
pub fn canvas_rect(central_rect: Rect) -> Rect {
    Rect::from_min_max(
        pos2(
            central_rect.min.x,
            (central_rect.min.y + LAYER_BAR_MIN_H).min(central_rect.max.y),
        ),
        central_rect.max,
    )
}

/// Compute the canvas fit rect. The zoom HUD floats over the canvas corner and
/// reserves no space, so the slide keeps the same small margin top and bottom.
#[must_use]
pub fn canvas_fit_rect(canvas_rect: Rect) -> Rect {
    let margin_x = 32.0;
    let margin_top = 20.0;
    let margin_bottom = margin_top;
    Rect::from_min_max(
        pos2(canvas_rect.min.x + margin_x, canvas_rect.min.y + margin_top),
        pos2(
            canvas_rect.max.x - margin_x,
            canvas_rect.max.y - margin_bottom,
        ),
    )
}

/// Compute the screen rect of an object on a slide, given the central panel rect.
#[must_use]
pub fn object_screen_rect(
    course: &Course,
    slide_id: &str,
    object_id: &str,
    central_rect: Rect,
) -> Option<Rect> {
    let slide = course.slide(slide_id)?;
    let (obj, _) = slide.object(object_id)?;
    let c_rect = canvas_rect(central_rect);
    let fit_rect = canvas_fit_rect(c_rect);
    let transform = SlideTransform::fit(fit_rect, course.slide_size)?;
    let obj_slide_rect = Rect::from_min_size(
        pos2(obj.frame.x, obj.frame.y),
        vec2(obj.frame.w, obj.frame.h),
    );
    Some(transform.to_screen_rect(obj_slide_rect))
}

/// Raw slide-space bounds covering the slide and, when enabled, every item's
/// drawn frame. Hostile or non-finite frames are ignored or clamped.
pub(crate) fn slide_work_bounds(
    slide_size: coursecraft_course::Size,
    items: &[DrawItem],
    show_off_slide: bool,
) -> Rect {
    let sw = slide_size.w as f32;
    let sh = slide_size.h as f32;
    if !sw.is_finite() || !sh.is_finite() || sw <= 0.0 || sh <= 0.0 {
        return Rect::NOTHING;
    }
    let mut bounds = Rect::from_min_size(pos2(0.0, 0.0), vec2(sw, sh));
    if !show_off_slide {
        return bounds;
    }
    let limit = coursecraft_course::MAX_OBJECT_FRAME_SIZE;
    if !limit.is_finite() || limit <= 0.0 {
        return bounds;
    }
    for item in items {
        let item_rect = coursecraft_render::item_bounds(item);
        if !item_rect.min.x.is_finite()
            || !item_rect.min.y.is_finite()
            || !item_rect.max.x.is_finite()
            || !item_rect.max.y.is_finite()
            || item_rect.max.x < item_rect.min.x
            || item_rect.max.y < item_rect.min.y
        {
            continue;
        }
        let clamped = Rect::from_min_max(
            pos2(
                item_rect.min.x.clamp(-limit, limit),
                item_rect.min.y.clamp(-limit, limit),
            ),
            pos2(
                item_rect.max.x.clamp(-limit, limit),
                item_rect.max.y.clamp(-limit, limit),
            ),
        );
        if clamped.is_positive() {
            bounds = bounds.union(clamped);
        }
    }
    bounds
}

/// The slide-space work area around the slide: the slide, any off-slide
/// objects when enabled, and pasteboard padding on all four sides.
#[must_use]
pub fn work_area_slide_bounds(
    slide_size: coursecraft_course::Size,
    items: &[DrawItem],
    show_off_slide: bool,
) -> Rect {
    let sw = slide_size.w as f32;
    let sh = slide_size.h as f32;
    if !sw.is_finite() || !sh.is_finite() || sw <= 0.0 || sh <= 0.0 {
        return Rect::NOTHING;
    }
    if !show_off_slide {
        return Rect::from_min_size(pos2(0.0, 0.0), vec2(sw, sh));
    }
    let bounds = slide_work_bounds(slide_size, items, true);
    let pad_x = (sw * 0.25).max(120.0);
    let pad_y = (sh * 0.25).max(120.0);
    Rect::from_min_max(
        pos2(bounds.min.x - pad_x, bounds.min.y - pad_y),
        pos2(bounds.max.x + pad_x, bounds.max.y + pad_y),
    )
}

/// Where the slide sits inside the scroll area at one zoom level.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CanvasLayout {
    /// Scrollable content size in screen pixels.
    pub(crate) content: egui::Vec2,
    /// Scaled slide size in screen pixels.
    pub(crate) slide: egui::Vec2,
    /// Slide top-left relative to the content origin.
    pub(crate) origin: egui::Vec2,
    /// Slide top-left in the unexpanded work area (used to keep the slide still).
    pub(crate) base_origin: egui::Vec2,
    /// Uniform slide-to-screen scale.
    pub(crate) scale: f32,
}

impl CanvasLayout {
    /// Scroll offset that puts the slide where it sits without extra work-room.
    fn default_scroll(&self) -> egui::Vec2 {
        self.origin - self.base_origin
    }
}

/// Lay out the slide and optional work area inside the canvas viewport.
///
/// The zoom scale always depends only on the slide, never on off-slide objects.
/// The scrollable content grows past its usual range only when an object really
/// lies beyond the visible viewport, and then only far enough to reach it with
/// a small margin.
pub(crate) fn canvas_layout(
    available: egui::Vec2,
    slide_size: coursecraft_course::Size,
    zoom: ZoomLevel,
    bounds: Rect,
) -> Option<CanvasLayout> {
    if !available.x.is_finite()
        || !available.y.is_finite()
        || available.x <= 0.0
        || available.y <= 0.0
    {
        return None;
    }
    let sw = slide_size.w as f32;
    let sh = slide_size.h as f32;
    if !sw.is_finite() || !sh.is_finite() || sw <= 0.0 || sh <= 0.0 {
        return None;
    }
    let fit_rect = canvas_fit_rect(Rect::from_min_size(pos2(0.0, 0.0), available));
    let fit = SlideTransform::fit(fit_rect, slide_size)?.scale();
    let is_fit = matches!(zoom, ZoomLevel::Fit);
    let scale = if is_fit {
        fit
    } else {
        zoom.fixed_scale().filter(|s| s.is_finite() && *s > 0.0)?
    };
    let scaled = vec2(sw * scale, sh * scale);
    if !scaled.x.is_finite() || !scaled.y.is_finite() || scaled.x <= 0.0 || scaled.y <= 0.0 {
        return None;
    }
    let base_content = if is_fit {
        // Fit fits the slide in the viewport; the work area only adds scroll
        // room when an object actually needs it.
        available
    } else {
        vec2(
            (scaled.x + 64.0).max(available.x),
            (scaled.y + 96.0).max(available.y),
        )
    };
    let base_origin = ((base_content - scaled) * 0.5).max(egui::Vec2::ZERO);

    let mut left = 0.0_f32;
    let mut right = 0.0_f32;
    let mut top = 0.0_f32;
    let mut bottom = 0.0_f32;
    let finite_bounds = bounds.min.x.is_finite()
        && bounds.min.y.is_finite()
        && bounds.max.x.is_finite()
        && bounds.max.y.is_finite()
        && bounds.max.x >= bounds.min.x
        && bounds.max.y >= bounds.min.y;
    if finite_bounds {
        let view_min = -base_origin / scale;
        let view_max = (base_content - base_origin) / scale;
        let margin = 24.0 / scale;
        let reach_left = if bounds.min.x < view_min.x {
            (view_min.x - bounds.min.x + margin) * scale
        } else {
            0.0
        };
        let reach_right = if bounds.max.x > view_max.x {
            (bounds.max.x - view_max.x + margin) * scale
        } else {
            0.0
        };
        let reach_top = if bounds.min.y < view_min.y {
            (view_min.y - bounds.min.y + margin) * scale
        } else {
            0.0
        };
        let reach_bottom = if bounds.max.y > view_max.y {
            (bounds.max.y - view_max.y + margin) * scale
        } else {
            0.0
        };
        if reach_left.is_finite() && reach_left > 0.0 {
            left = reach_left;
        }
        if reach_right.is_finite() && reach_right > 0.0 {
            right = reach_right;
        }
        if reach_top.is_finite() && reach_top > 0.0 {
            top = reach_top;
        }
        if reach_bottom.is_finite() && reach_bottom > 0.0 {
            bottom = reach_bottom;
        }
    }
    let content = vec2(base_content.x + left + right, base_content.y + top + bottom);
    let origin = base_origin + vec2(left, top);
    if !content.x.is_finite()
        || !content.y.is_finite()
        || content.x <= 0.0
        || content.y <= 0.0
        || !origin.x.is_finite()
        || !origin.y.is_finite()
    {
        return None;
    }
    Some(CanvasLayout {
        content,
        slide: scaled,
        origin,
        base_origin,
        scale,
    })
}

/// Apply a trackpad pinch (or Ctrl+scroll) over the canvas. Returns the scroll
/// offset that keeps the point under the pointer still.
fn pinch_canvas_zoom(
    editor: &mut Editor,
    ui: &Ui,
    viewport: Rect,
    available: egui::Vec2,
    slide_size: coursecraft_course::Size,
    bounds: Rect,
) -> Option<egui::Vec2> {
    let delta = ui.input(|i| i.zoom_delta());
    if !delta.is_finite() || delta <= 0.0 || (delta - 1.0).abs() < 0.0001 {
        return None;
    }
    if editor.ui.canvas_drag.is_some() || !ui.rect_contains_pointer(viewport) {
        return None;
    }
    let pointer = ui.input(|i| i.pointer.hover_pos())?;
    let slide_rect = editor.ui.last_slide_rect?;
    let slide_w = slide_size.w as f32;
    if !slide_w.is_finite() || slide_w <= 0.0 {
        return None;
    }
    let current = editor
        .ui
        .zoom
        .fixed_scale()
        .unwrap_or_else(|| slide_rect.width() / slide_w);
    if !current.is_finite() || current <= 0.0 {
        return None;
    }
    let scale = (current * delta).clamp(PINCH_ZOOM_RANGE.0, PINCH_ZOOM_RANGE.1);
    if scale == current {
        return None;
    }
    editor.ui.zoom = ZoomLevel::Custom(scale);

    let in_slide = (pointer - slide_rect.min) / current;
    let layout = canvas_layout(available, slide_size, editor.ui.zoom, bounds)?;
    Some(layout.origin + in_slide * scale - (pointer - viewport.min))
}

/// The scroll offset that keeps the slide point under the viewport centre in place
/// after the zoom level changed (a zoom button or key). Fit puts the slide back
/// in the centre, with the work area reachable by scrolling.
fn keep_centre_on_zoom(
    previous: Rect,
    previous_scale: f32,
    viewport: Rect,
    layout: &CanvasLayout,
    zoom: ZoomLevel,
) -> Option<egui::Vec2> {
    if zoom.fixed_scale().is_none() {
        return Some(layout.default_scroll());
    }
    if !previous_scale.is_finite()
        || previous_scale <= 0.0
        || !layout.scale.is_finite()
        || layout.scale <= 0.0
    {
        return None;
    }
    let in_slide = (viewport.center() - previous.min) / previous_scale;
    Some(layout.origin + in_slide * layout.scale - viewport.size() * 0.5)
}

pub(super) fn screen_rect_to_slide(t: &SlideTransform, rect: Rect) -> Rect {
    let a = t.to_slide_pos(rect.min);
    let b = t.to_slide_pos(rect.max);
    Rect::from_min_max(
        pos2(a.x.min(b.x), a.y.min(b.y)),
        pos2(a.x.max(b.x), a.y.max(b.y)),
    )
}

/// Replace missing images with a neutral authoring placeholder, so a course that
/// has not chosen its image yet reads as "no image yet" rather than an error.
pub(crate) fn apply_canvas_state_preview(
    items: &mut Vec<DrawItem>,
    obj: &coursecraft_course::Object,
    preview_state: &str,
    theme: Option<&coursecraft_course::Theme>,
    value: Option<&coursecraft_course::Value>,
) {
    let preview_items = coursecraft_render::compose_object_items(obj, preview_state, theme, value);
    if preview_items.is_empty() {
        return;
    }
    let matches_obj =
        |it: &DrawItem| matches!(&it.hit, Hit::Object(id) | Hit::DragItem(id) if id == &obj.id);
    if let Some(pos) = items.iter().position(matches_obj) {
        let mut insert_at = pos;
        let mut idx = 0usize;
        items.retain(|it| {
            let keep = !matches_obj(it);
            if !keep && idx < pos {
                insert_at = insert_at.saturating_sub(1);
            }
            idx += 1;
            keep
        });
        items.splice(insert_at..insert_at, preview_items);
    } else {
        items.extend(preview_items);
    }
}

pub(crate) fn canvas_media_fingerprint(media: &[(String, std::sync::Arc<[u8]>)]) -> (usize, u64) {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for (name, bytes) in media {
        for &b in name.as_bytes() {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        let ptr = bytes.as_ptr() as usize as u64;
        hash ^= ptr ^ (bytes.len() as u64);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (media.len(), hash)
}

pub(crate) fn missing_images_as_placeholders(
    items: &mut [DrawItem],
    media: &[(String, std::sync::Arc<[u8]>)],
    media_index: Option<&std::collections::HashMap<String, usize>>,
) {
    for item in items {
        if let Visual::Image {
            src, frame: None, ..
        } = &item.visual
        {
            let exists = match media_index {
                Some(index) => match index.get(src.as_str()) {
                    Some(&idx) => {
                        media.get(idx).is_some_and(|(name, _)| name == src)
                            || media.iter().any(|(name, _)| name == src)
                    }
                    None => false,
                },
                None => media.iter().any(|(name, _)| name == src),
            };
            if !exists {
                item.visual = Visual::ImagePlaceholder {
                    label: "No image yet".to_owned(),
                };
            }
        }
    }
}

/// Show the layers strip, the central slide canvas, and the floating zoom HUD.
#[allow(clippy::cognitive_complexity)]
pub fn show_canvas_and_layers(editor: &mut Editor, ui: &mut Ui) {
    ui.spacing_mut().item_spacing.y = 0.0;

    editor.ui.edit_state_dim_toggle_rect = None;
    if editor.ui.editing_state.is_some() {
        show_edit_state_banner(editor, ui);
    }
    if !editor.ui.master_view
        && editor
            .session
            .course
            .slide(&editor.selection.slide)
            .is_some()
    {
        show_layer_bar(editor, ui);
    }

    let available_size = ui.available_size();
    if !available_size.x.is_finite()
        || !available_size.y.is_finite()
        || available_size.x <= 0.0
        || available_size.y <= 0.0
    {
        return;
    }

    let viewport_rect = ui.available_rect_before_wrap();
    let p = coursecraft_render::palette(ui.ctx());
    // While the eyedropper is picking, the canvas draws as usual but ignores
    // input: the picking click must not select or deselect anything.
    let eyedropper_owns_input = crate::eyedropper::swallows_canvas_input(ui.ctx());

    let slide_size = editor.session.course.slide_size;
    let show_off_slide = editor.ui.prefs.show_off_slide_objects;
    let screen = ui
        .ctx()
        .data(|d| d.get_temp::<Rect>(egui::Id::unique("coursecraft_screen_rect")))
        .unwrap_or_else(|| ui.ctx().content_rect());
    let hud_bounds = viewport_rect.intersect(screen);
    let zoom_label = editor.ui.zoom.label();
    let zoom_val_w = zoom_value_button_width(ui, &zoom_label);
    let zoom_hud_w =
        (8.0 + coursecraft_render::CONTROL_COMPACT * 2.0 + 4.0 + zoom_val_w + 10.0).max(132.0);
    let zoom_hud_h = 32.0;
    let zoom_hud_pos = pos2(
        (hud_bounds.max.x - zoom_hud_w - 8.0).max(hud_bounds.min.x + 4.0),
        (hud_bounds.max.y - zoom_hud_h - 8.0).max(hud_bounds.min.y + 4.0),
    );
    let zoom_hud_rect = Rect::from_min_size(zoom_hud_pos, vec2(zoom_hud_w, zoom_hud_h));

    editor.sync_drag_preview(ui.ctx());
    let drag_preview_seq = editor
        .ui
        .drag_preview
        .seq_for(editor.session.revision, &editor.selection.slide);
    let (now, pass) = (ui.input(|i| i.time), ui.ctx().cumulative_pass_nr());
    editor
        .ui
        .drag_preview
        .note_canvas_pass(pass, drag_preview_seq.is_some());
    let Some(course_slide) = editor.session.course.slide(&editor.selection.slide) else {
        let painter = ui.painter_at(viewport_rect);
        painter.rect_filled(viewport_rect, CornerRadius::ZERO, p.canvas);
        painter.text(
            viewport_rect.center(),
            Align2::CENTER_CENTER,
            crate::tl!("No slide selected"),
            FontId::proportional(16.0),
            p.text_secondary,
        );
        return;
    };
    let slide = editor
        .ui
        .drag_preview
        .slide_for(editor.session.revision, &editor.selection.slide)
        .unwrap_or(course_slide);

    let extra_layers = editor
        .ui
        .layers
        .extra_layer_ids(slide, editor.selection.layer.as_deref());
    let base_slide_view = editor.session.course.editor.base_slide_view;
    let hide_base_view = editor.selection.layer.is_some()
        && base_slide_view == coursecraft_course::BaseSlideView::Hide;
    let selected_marker_id = editor.selection.object.as_deref().filter(|sel| {
        slide.object(sel).is_some_and(|(obj, _)| {
            matches!(obj.kind, coursecraft_course::ObjectKind::Marker { .. })
        })
    });
    let eyedropper_active = crate::eyedropper::is_active(ui.ctx());
    let dim_edit_object = editor
        .ui
        .editing_state
        .as_ref()
        .filter(|_| editor.ui.dim_other_objects_in_edit_state && !eyedropper_active)
        .map(|session| session.object_id.as_str());
    let inline_edit_target =
        editor
            .ui
            .inline_edit
            .as_ref()
            .map(|edit| crate::InlineEditTargetRef {
                object: edit.object.as_str(),
                cell: edit.cell,
                is_extra: edit.extra_id.is_some(),
            });
    let media_fp = canvas_media_fingerprint(&editor.media);
    editor
        .ui
        .hover_preview
        .set_enabled(editor.ui.prefs.preview_choices_on_hover);
    editor
        .ui
        .anim_preview
        .set_hover_enabled(editor.ui.prefs.preview_choices_on_hover);
    let active_hover = editor
        .ui
        .hover_preview
        .active(now, pass, editor.session.revision, &editor.selection.slide)
        .cloned();
    // A previewed slide design moves objects, so what is drawn over them from the course
    // (handles, hotspots, timeline motion) waits until the preview ends.
    let design_preview = matches!(
        active_hover,
        Some(crate::hover_preview::HoverTarget::SlideDesign { .. })
    );
    // A previewed theme draws from a recoloured copy of the visible slide.
    let themed = active_hover.as_ref().and_then(|target| {
        editor.ui.hover_preview.themed_course_with_media(
            &editor.session.course,
            target,
            editor.session.revision,
            &editor.selection.slide,
            media_fp,
        )
    });
    let hover_preview_key = active_hover.as_ref().and_then(|target| match target {
        crate::hover_preview::HoverTarget::Transition(_) => None,
        other => Some(other.key()),
    });
    let hovered_state = if editor.ui.editing_state.is_none()
        && !editor.selection.is_multi()
        && editor
            .ui
            .states
            .hovered_state_pass
            .is_some_and(|p| p.saturating_add(1) >= pass)
    {
        editor
            .ui
            .states
            .hovered_state_preview
            .as_deref()
            .filter(|name| {
                editor
                    .selection
                    .object
                    .as_deref()
                    .and_then(|id| slide.object(id))
                    .is_some_and(|(obj, _)| obj.has_state(name))
            })
    } else {
        None
    };
    let preview_state = editor
        .selection
        .object
        .as_deref()
        .zip(hovered_state.or(editor.ui.preview_state.as_deref()));

    let cached_items = if let Some(hit) = editor.ui.canvas_compose_cache.get_if_matching(
        editor.session.revision,
        &editor.selection.slide,
        editor.selection.layer.as_deref(),
        &extra_layers,
        base_slide_view,
        selected_marker_id,
        preview_state,
        dim_edit_object,
        inline_edit_target,
        media_fp,
        hover_preview_key.as_ref(),
        drag_preview_seq,
    ) {
        hit
    } else {
        let dim_base = editor.selection.layer.is_some()
            && base_slide_view == coursecraft_course::BaseSlideView::Dim;
        #[cfg(test)]
        crate::guard_counters::note_canvas_compose();
        let mut local_style = None;
        let ov = build_hover_override(
            &editor.session.course,
            active_hover.as_ref(),
            &mut local_style,
        );
        let themed_slide = themed
            .as_deref()
            .and_then(|c| c.slide(&editor.selection.slide).map(|s| (c, s)));
        let (drawn_course, drawn_slide) = themed_slide.unwrap_or((&editor.session.course, slide));
        let mut composed = coursecraft_render::compose_authoring_layers_with_override(
            drawn_course,
            drawn_slide,
            editor.selection.layer.as_deref(),
            &extra_layers,
            dim_base,
            !hide_base_view,
            &ov,
        );
        // One pass over the slide's objects, not a lookup per composed item.
        // The first object with an id wins, like `Slide::object`.
        let mut hidden_by_id: std::collections::HashMap<&str, bool> =
            std::collections::HashMap::new();
        for object in slide
            .objects
            .iter()
            .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter()))
        {
            hidden_by_id
                .entry(object.id.as_str())
                .or_insert(object.editor_hidden);
        }
        if hidden_by_id.values().any(|hidden| *hidden) {
            composed.retain(|item| {
                !matches!(&item.hit, Hit::Object(id)
                        if hidden_by_id.get(id.as_str()).copied().unwrap_or(false))
            });
        }
        for item in &mut composed {
            if matches!(item.visual, Visual::Table(_)) {
                item.show_table_overflow = true;
            }
        }
        coursecraft_render::adjust_question_prompt_layout(
            ui.ctx(),
            &mut composed,
            drawn_slide,
            Some(&drawn_course.theme),
            editor.session.course.slide_size,
        );
        if let Some((sel_obj_id, preview_state_name)) = preview_state
            && let Some((obj, _)) = drawn_slide.object(sel_obj_id)
        {
            apply_canvas_state_preview(
                &mut composed,
                obj,
                preview_state_name,
                Some(&drawn_course.theme),
                crate::states::course_input_value(&editor.session.course, obj),
            );
        }
        if let Some(selected) = selected_marker_id
            && let Some((_, layer)) = slide.object(selected)
            && let Some(index) = composed.iter().position(|item| {
                matches!(&item.hit, Hit::Object(id) if id == selected)
                    && matches!(item.visual, Visual::Marker { .. })
            })
        {
            let siblings = layer
                .and_then(|id| slide.layer(id))
                .map_or(slide.objects.as_slice(), |layer| layer.objects.as_slice());
            let ids: std::collections::HashSet<&str> =
                siblings.iter().map(|object| object.id.as_str()).collect();
            let top = composed.iter().rposition(|item| {
                    matches!(&item.hit, Hit::Object(id) | Hit::DragItem(id) if ids.contains(id.as_str()))
                }).unwrap_or(index);
            let mut marker = composed.remove(index);
            if let Visual::Marker { open, .. } = &mut marker.visual {
                *open = true;
            }
            composed.insert(top, marker);
        }
        if let Some(edit) = &editor.ui.inline_edit {
            hide_edited_text(&mut composed, edit);
        }
        missing_images_as_placeholders(&mut composed, &editor.media, Some(editor.media.index()));
        if let Some(edit_obj_id) = dim_edit_object {
            for item in &mut composed {
                item.dimmed = !matches!(&item.hit, Hit::Object(id) if id == edit_obj_id);
            }
        }
        let arc_items: std::sync::Arc<[DrawItem]> = std::sync::Arc::from(composed);
        let selected_marker_owned = selected_marker_id.map(str::to_owned);
        let preview_state_owned = preview_state.map(|(o, s)| (o.to_owned(), s.to_owned()));
        let editing_state_owned = dim_edit_object.map(str::to_owned);
        let inline_edit_owned = inline_edit_target
            .map(|target| (target.object.to_owned(), target.cell, target.is_extra));
        editor.ui.canvas_compose_cache.store(
            editor.session.revision,
            &editor.selection.slide,
            editor.selection.layer.as_deref(),
            extra_layers,
            base_slide_view,
            selected_marker_owned.as_deref(),
            preview_state_owned
                .as_ref()
                .map(|(o, s)| (o.as_str(), s.as_str())),
            editing_state_owned.as_deref(),
            inline_edit_owned
                .as_ref()
                .map(|(o, cell, extra)| crate::InlineEditTargetRef {
                    object: o.as_str(),
                    cell: *cell,
                    is_extra: *extra,
                }),
            media_fp,
            hover_preview_key,
            drag_preview_seq,
            std::sync::Arc::clone(&arc_items),
        );
        arc_items
    };
    let dragging = editor.ui.canvas_drag.is_some()
        || editor.ui.placement_drag.is_some()
        || editor.ui.drag_preview.is_active();
    let bounds = if dragging && show_off_slide {
        editor
            .ui
            .work_area_bounds
            .unwrap_or_else(|| slide_work_bounds(slide_size, &cached_items, true))
    } else {
        slide_work_bounds(slide_size, &cached_items, show_off_slide)
    };
    editor.ui.work_area_bounds = Some(bounds);
    let pinch_scroll = pinch_canvas_zoom(
        editor,
        ui,
        viewport_rect,
        available_size,
        slide_size,
        bounds,
    );
    let zoom_changed = editor
        .ui
        .zoom_drawn
        .is_some_and(|drawn| drawn != editor.ui.zoom);
    editor.ui.zoom_drawn = Some(editor.ui.zoom);
    let Some(layout) = canvas_layout(available_size, slide_size, editor.ui.zoom, bounds) else {
        return;
    };
    let default_scroll = layout.default_scroll();
    let slide_w = slide_size.w as f32;
    let offset = pinch_scroll.or_else(|| {
        if zoom_changed {
            if let Some(previous) = editor.ui.last_slide_rect {
                let previous_scale = if slide_w.is_finite() && slide_w > 0.0 {
                    previous.width() / slide_w
                } else {
                    0.0
                };
                return keep_centre_on_zoom(
                    previous,
                    previous_scale,
                    viewport_rect,
                    &layout,
                    editor.ui.zoom,
                );
            }
            return Some(default_scroll);
        }
        match editor.ui.work_area_default_scroll {
            None => Some(default_scroll),
            Some(prev_default) if prev_default != default_scroll => Some(
                editor
                    .ui
                    .work_area_scroll_offset
                    .map_or(default_scroll, |prev_scroll| {
                        prev_scroll + (default_scroll - prev_default)
                    }),
            ),
            Some(_) => None,
        }
    });
    editor.ui.work_area_default_scroll = Some(default_scroll);
    let mut scroll_area = ScrollArea::both()
        .id_salt("canvas_scroll_area")
        .auto_shrink([false, false]);
    if let Some(offset) = offset
        && offset.x.is_finite()
        && offset.y.is_finite()
    {
        scroll_area = scroll_area.scroll_offset(
            offset
                .max(egui::Vec2::ZERO)
                .min((layout.content - available_size).max(egui::Vec2::ZERO)),
        );
    }
    let mut clicked_comment_pin: Option<String> = None;
    let scroll_output = scroll_area.show(ui, |ui| {
        let (canvas_rect, response) =
            ui.allocate_exact_size(layout.content, Sense::click_and_drag());
        let painter = ui.painter_at(canvas_rect);
        painter.rect_filled(canvas_rect, CornerRadius::ZERO, p.canvas);
        let slide_rect = Rect::from_min_size(canvas_rect.min + layout.origin, layout.slide);
        let Some(t) = SlideTransform::fit(slide_rect, slide_size) else {
            return;
        };
        let crop_cancelled =
            editor.ui.crop_edit.is_some() && ui.input(|i| i.key_pressed(egui::Key::Escape));
        if crop_cancelled {
            editor.cancel_crop();
        }
        editor.ui.last_slide_rect = Some(t.slide_rect());
        editor.ui.last_canvas_rect = Some(
            canvas_rect
                .intersect(hud_bounds)
                .intersect(painter.clip_rect()),
        );
        crate::content_region::mark_content_region(ui.ctx(), ui.layer_id(), t.slide_rect());
        editor.ui.last_zoom_hud_rect = Some(zoom_hud_rect);
        enter_edits_selection(editor, ui);

        let scroll_to_object = editor.ui.scroll_to_object.take();
        let Some(course_slide) = editor.session.course.slide(&editor.selection.slide) else {
            return;
        };
        let slide = editor
            .ui
            .drag_preview
            .slide_for(editor.session.revision, &editor.selection.slide)
            .unwrap_or(course_slide);
        if let Some(target_id) = scroll_to_object
            && let Some((obj, _)) = slide.object(&target_id)
        {
            let obj_rect = t.to_screen_rect(Rect::from_min_size(
                pos2(obj.frame.x, obj.frame.y),
                vec2(obj.frame.w, obj.frame.h),
            ));
            ui.scroll_to_rect(obj_rect, Some(egui::Align::Center));
        }

        let mut drag_items: Option<Vec<DrawItem>> = None;

        let popup_was_open = ui
            .ctx()
            .data(|d| d.get_temp::<bool>(egui::Id::unique("coursecraft_popup_open_prev_frame")))
            .unwrap_or(false);
        if !eyedropper_owns_input
            && !popup_was_open
            && !egui::Popup::is_any_open(ui.ctx())
            && ui.input(|i| i.key_pressed(egui::Key::Escape))
        {
            let had_tool = editor.ui.placement_tool.is_some();
            let had_draw = editor.ui.draw.is_some();
            let had_path_edit = editor.ui.path_edit.is_some();
            let had_placement_drag = editor.ui.placement_drag.is_some();
            let had_drag = editor.ui.canvas_drag.is_some();
            let had_edit = editor.ui.inline_edit.is_some();
            let had_crop = crop_cancelled || editor.ui.crop_edit.is_some();
            let had_drag_preview = editor.ui.drag_preview.is_active()
                || crate::drag_preview::cancelled_this_pass(ui.ctx(), pass);
            if editor.ui.drag_preview.is_active() {
                crate::drag_preview::cancel_active_drag(ui.ctx());
                editor.ui.drag_preview.clear();
                ui.ctx().request_repaint();
            }
            editor.ui.placement_tool = None;
            editor.ui.placement_drag = None;
            editor.ui.draw = None;
            editor.ui.path_edit = None;
            editor.ui.canvas_drag = None;
            editor.ui.snap_guides.clear();
            editor.ui.spacing_guides.clear();
            let other_modal = editor.ui.show_shortcuts_dialog
                || editor.ui.show_course_settings_window
                || editor.ui.show_theme_window
                || editor.edit_keys_blocked();
            if !had_tool
                && !had_draw
                && !had_path_edit
                && !had_placement_drag
                && !had_drag
                && !had_edit
                && !had_crop
                && !had_drag_preview
                && !other_modal
                && !ui.ctx().egui_wants_keyboard_input()
                && !ui.memory(|m| m.focused().is_some())
            {
                if editor
                    .ui
                    .editing_state
                    .as_mut()
                    .is_some_and(|s| s.selected_extra.take().is_some())
                {
                    // Cleared selected_extra; keep editing_state active.
                } else if editor.ui.editing_state.is_some() {
                    editor.exit_edit_state();
                } else if editor.ui.table_cell.is_some() && editor.selection.object.is_some() {
                    // The first Escape leaves the selected cells, keeping the table.
                    editor.ui.set_table_cell(None);
                } else {
                    editor.selection.clear_objects();
                }
            }
        }

        let modifiers = ui.input(|i| i.modifiers);
        let primary_pressed = ui.input(|i| i.pointer.primary_pressed());
        let current_pointer = ui
            .input(|i| i.pointer.interact_pos())
            .or_else(|| response.interact_pointer_pos());

        // A pointer over a menu, popup or window drawn over the canvas is treated
        // like one over the zoom HUD: it cannot place, draw, crop or click away.
        let pointer_in_hud = current_pointer.is_some_and(|p| zoom_hud_rect.contains(p))
            || current_pointer.is_some_and(|p| !crate::widgets::pointer_reaches(ui, p))
            || current_pointer.is_some_and(|p| {
                crate::rulers::captures(
                    &editor.session.course.editor,
                    &editor.ui.rulers,
                    canvas_rect,
                    &t,
                    p,
                )
            });
        // Comment pins for the shown slide and layer, worked out before the
        // object input below so a press on a pin never selects or moves the
        // object under it. Pins are editor chrome, never course objects.
        let comment_pins = if crate::comments_panel::comments_shown(
            &editor.session.course,
            &editor.ui.comments_panel,
        ) {
            crate::comments_panel::canvas_pins(
                &editor.session.course,
                &editor.selection.slide,
                editor.selection.layer.as_deref(),
                &t,
            )
        } else {
            Vec::new()
        };
        editor.ui.comment_pin_rects = comment_pins
            .iter()
            .map(|pin| (pin.comment_id.clone(), pin.rect))
            .collect();
        let pin_under_pointer = current_pointer.and_then(|pos| {
            comment_pins
                .iter()
                .rev()
                .find(|pin| pin.rect.contains(pos))
                .map(|pin| pin.comment_id.clone())
        });
        let was_editing = editor.ui.inline_edit.is_some();
        let space_held = ui.input(|i| i.key_down(egui::Key::Space))
            && !was_editing
            && !ui.ctx().egui_wants_keyboard_input();
        let middle_down = ui.input(|i| i.pointer.button_down(egui::PointerButton::Middle));
        let pan_active = !eyedropper_owns_input
            && !pointer_in_hud
            && !was_editing
            && editor.ui.crop_edit.is_none()
            && ((space_held
                && editor.ui.canvas_drag.is_none()
                && editor.ui.placement_drag.is_none())
                || (middle_down && current_pointer.is_some_and(|p| canvas_rect.contains(p))));
        if pan_active {
            if middle_down || ui.input(|i| i.pointer.primary_down()) {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                let delta = ui.input(|i| i.pointer.delta());
                if delta != egui::Vec2::ZERO && delta.x.is_finite() && delta.y.is_finite() {
                    ui.scroll_with_delta_animation(delta, egui::style::ScrollAnimation::none());
                }
            } else if space_held {
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
            }
        }

        let playhead_ms = editor.ui.timeline.playhead_ms;
        // A live animation preview (▶ Preview, a picked or hovered effect) plays over the
        // resting slide even when the paused playhead is past 0; playing the timeline wins.
        let time_view = editor.timeline_playback.is_playing()
            || (playhead_ms > 0 && !editor.ui.anim_preview.is_playing());
        let input_animated = if time_view {
            editor
                .session
                .course
                .slide(&editor.selection.slide)
                .map(|slide| {
                    let masters = if hide_base_view {
                        Vec::new()
                    } else {
                        editor.session.course.slide_masters(slide)
                    };
                    timeline_animated_items(
                        &cached_items,
                        slide,
                        &masters,
                        editor.session.course.slide_size,
                        playhead_ms,
                    )
                })
        } else {
            None
        };

        let gesture_active = editor.ui.canvas_drag.is_some()
            || editor.ui.placement_drag.is_some()
            || editor.ui.draw.is_some();
        let was_cropping = editor.ui.crop_edit.is_some();
        if was_cropping {
            crop_input(editor, ui, &t, current_pointer, canvas_rect, pointer_in_hud);
        } else if !eyedropper_owns_input
            && (!pointer_in_hud || gesture_active)
            && !was_editing
            && !pan_active
        {
            if matches!(
                editor.ui.placement_tool,
                Some(
                    PlacementTool::Draw(_)
                        | PlacementTool::Hotspot(coursecraft_course::HotspotObjectShape::Freeform)
                )
            ) {
                ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
                process_draw_tool(editor, &t, ui, &response);
            } else if editor.ui.placement_tool.is_some() {
                ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
                let press_pos = if pointer_in_hud {
                    None
                } else {
                    ui.input(|i| {
                        i.pointer
                            .primary_pressed()
                            .then(|| i.pointer.interact_pos())
                    })
                    .flatten()
                    .filter(|p| canvas_rect.contains(*p))
                };
                if let Some(pos) = press_pos {
                    let start_slide = t.to_slide_pos(pos);
                    if finite_pos(start_slide) {
                        editor.ui.placement_drag = Some(PlacementDrag {
                            start_slide,
                            frame: Rect::from_min_size(start_slide, vec2(0.0, 0.0)),
                        });
                    }
                }
                if editor.ui.placement_drag.is_some() {
                    process_placement_drag(editor, &t, ui);
                }
            } else if editor.ui.format_painter.is_some() {
                if !pointer_in_hud && current_pointer.is_some_and(|p| canvas_rect.contains(p)) {
                    ui.ctx().set_cursor_icon(CursorIcon::Copy);
                }
                if !pointer_in_hud
                    && pin_under_pointer.is_none()
                    && (response.clicked() || response.drag_stopped())
                    && let Some(pos) = current_pointer
                {
                    let click_items = input_animated.as_deref().unwrap_or(&cached_items);
                    handle_canvas_click(
                        editor,
                        pos,
                        &t,
                        click_items,
                        modifiers,
                        ui.ctx().pixels_per_point(),
                    );
                }
            } else {
                if !pointer_in_hud
                    && pin_under_pointer.is_none()
                    && editor.ui.canvas_drag.is_none()
                    && (response.is_pointer_button_down_on() || response.drag_started())
                    && primary_pressed
                    && let Some(start_pos) = current_pointer
                {
                    start_drag_if_pressed(
                        editor,
                        start_pos,
                        &t,
                        input_animated.as_deref().unwrap_or(&cached_items),
                        modifiers,
                        ui.ctx().pixels_per_point(),
                    );
                }

                if editor.ui.canvas_drag.is_some() {
                    let mut owned = cached_items.to_vec();
                    process_active_drag(editor, &mut owned, &t, ui);
                    drag_items = Some(owned);
                }
                if !pointer_in_hud
                    && pin_under_pointer.is_none()
                    && response.clicked()
                    && let Some(pos) = current_pointer
                {
                    let click_items = input_animated
                        .as_deref()
                        .unwrap_or(drag_items.as_deref().unwrap_or(&cached_items));
                    if response.double_clicked() {
                        handle_canvas_double_click(
                            editor,
                            pos,
                            &t,
                            click_items,
                            modifiers,
                            ui.ctx().pixels_per_point(),
                        );
                    } else {
                        handle_canvas_click(
                            editor,
                            pos,
                            &t,
                            click_items,
                            modifiers,
                            ui.ctx().pixels_per_point(),
                        );
                    }
                }
            }
        }

        let items: &[DrawItem] = drag_items.as_deref().unwrap_or(&cached_items);

        // Right-click acts on what is under the pointer. An unselected object
        // becomes the selection first; a selected one keeps a multi-selection.
        // Crop, inline text editing and placement tools keep their old menu.
        let special_mode = editor.ui.placement_tool.is_some()
            || editor.ui.crop_edit.is_some()
            || editor.ui.inline_edit.is_some();
        if !eyedropper_owns_input
            && pin_under_pointer.is_none()
            && !special_mode
            && response.secondary_clicked()
            && let Some(pos) = current_pointer
        {
            handle_canvas_secondary_click(
                editor,
                pos,
                &t,
                input_animated.as_deref().unwrap_or(items),
                ui.ctx().pixels_per_point(),
            );
        }
        editor.reconcile_placeholder_selection();
        let mut hovered_border = None;
        if !special_mode
            && !eyedropper_owns_input
            && editor.ui.format_painter.is_none()
            && !editor.is_editing_custom_state()
            && let Some(pos) = response.hover_pos()
            && let Some((id, _)) = hit_test::unfilled_placeholder_at(editor, t.to_slide_pos(pos))
            && hit_test::pick_object(
                &editor.session.course,
                &editor.selection,
                t.to_slide_pos(pos),
                input_animated.as_deref().unwrap_or(items),
                t.scale(),
                ui.ctx().pixels_per_point(),
            ).is_none()
        {
            response.clone().on_hover_text(crate::tl!(
                "Unfilled placeholders are never shown to learners, so removing them is optional. Click the border to select, or right-click to delete."
            ));
            if hit_test::unfilled_placeholder_border_at(editor, t.to_slide_pos(pos), t.scale()).is_some() {
                hovered_border = Some(id);
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
        }
        response.context_menu(|ui| show_canvas_context_menu(editor, ui, special_mode));
        let kb_menu_id = response.id.with("keyboard_context_menu");
        let kb_trigger = !eyedropper_owns_input
            && !editor.edit_keys_blocked()
            && !ui.ctx().egui_wants_keyboard_input()
            && editor.ui.last_active_area == crate::ActiveArea::Canvas
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::SHIFT, egui::Key::F10));
        if kb_trigger {
            editor.ui.context_placeholder = editor.ui.selected_placeholder.clone();
            let slide_anchor = keyboard_context_slide_pos(editor, &t);
            editor.ui.canvas_context_pos = Some(slide_anchor);
            let screen_anchor = t.to_screen_pos(slide_anchor);
            let clamped = egui::pos2(
                screen_anchor
                    .x
                    .clamp(response.rect.left(), response.rect.right()),
                screen_anchor
                    .y
                    .clamp(response.rect.top(), response.rect.bottom()),
            );
            editor.ui.canvas_kb_menu_anchor = Some(clamped);
            egui::Popup::open_id(ui.ctx(), kb_menu_id);
        }
        if egui::Popup::is_id_open(ui.ctx(), kb_menu_id) {
            let anchor = editor
                .ui
                .canvas_kb_menu_anchor
                .unwrap_or_else(|| response.rect.center());
            egui::Popup::menu(&response)
                .id(kb_menu_id)
                .anchor(egui::PopupAnchor::Position(anchor))
                .show(|ui| show_canvas_context_menu(editor, ui, special_mode));
        } else {
            editor.ui.canvas_kb_menu_anchor = None;
        }

        // Timeline video: flush the newest seek first, then let the
        // painter draw, for each video whose timing includes the
        // playhead, the backend's newest frame for
        // `playhead_ms - timing.start_ms`. The texture store keeps the
        // last frame while a seek is in flight (never a blank flash).
        // On wasm `TimelinePlayback` uses the null backend, so the
        // web editor keeps its placeholder (M12 step 2).
        let playhead_ms = editor.ui.timeline.playhead_ms;
        editor.timeline_playback.flush_seeks(playhead_ms);
        if editor.timeline_playback.needs_repaint(playhead_ms) {
            ui.ctx().request_repaint();
        }
        sync_inline_edit_live_rect_before_paint(editor, ui.ctx());
        let memory = crate::MemoryMediaSource::from_store(&editor.media);
        let source = crate::TimelineMediaSource {
            inner: &memory,
            playback: &editor.timeline_playback,
            playhead_ms,
        };
        let mut local_paint_style = None;
        let paint_ov = build_hover_override(
            &editor.session.course,
            active_hover.as_ref(),
            &mut local_paint_style,
        );
        let theme = themed
            .as_deref()
            .map(|c| &c.theme)
            .or(Some(&editor.session.course.theme));
        let slide_bg = editor
            .ui
            .drag_preview
            .slide_for(editor.session.revision, &editor.selection.slide)
            .or_else(|| editor.session.course.slide(&editor.selection.slide))
            .map(|s| {
                let (course, s) = themed
                    .as_deref()
                    .and_then(|c| c.slide(&editor.selection.slide).map(|s| (c, s)))
                    .unwrap_or((&editor.session.course, s));
                coursecraft_render::slide_background_with_override(course, s, &paint_ov)
            });

        // Slide drop shadow behind the slide canvas
        let shadow_mode = coursecraft_render::theme_mode(ui.ctx());
        painter.add(
            coursecraft_render::slide_shadow(shadow_mode)
                .as_shape(t.slide_rect(), CornerRadius::ZERO),
        );

        // While playing or scrubbed past 0, show objects at `playhead_ms`
        // (hidden outside their start/end, with entrance/exit progress). At
        // playhead 0 when paused, every object stays at rest for editing.
        let animated = if time_view && !design_preview {
            editor
                .ui
                .drag_preview
                .slide_for(editor.session.revision, &editor.selection.slide)
                .or_else(|| editor.session.course.slide(&editor.selection.slide))
                .map(|slide| {
                    let effective_master = paint_ov.master.unwrap_or(slide.master.as_deref());
                    let master_hidden = slide.hide_master_graphics
                        && slide.master.is_some()
                        && effective_master == slide.master.as_deref();
                    let masters = editor
                        .session
                        .course
                        .slide_masters_with(effective_master, hide_base_view || master_hidden);
                    timeline_animated_items(
                        items,
                        slide,
                        &masters,
                        editor.session.course.slide_size,
                        playhead_ms,
                    )
                })
        } else {
            // A live preview (M46 phase 5) plays the selected objects' animation in place;
            // pressing on the canvas stops it.
            if editor.ui.anim_preview.is_playing()
                && ui.input(|i| {
                    i.pointer.any_pressed()
                        && i.pointer.interact_pos().is_some_and(|p| {
                            editor.ui.prefs.show_off_slide_objects || t.slide_rect().contains(p)
                        })
                })
            {
                editor.ui.anim_preview.stop();
            }
            let ids = editor.selection.ids();
            let (now, pass) = (ui.input(|i| i.time), ui.ctx().cumulative_pass_nr());
            let previewed = editor.ui.anim_preview.items(
                &editor.session.course,
                (&editor.selection.slide, &ids),
                items,
                now,
                pass,
            );
            if previewed.is_some() {
                ui.ctx().request_repaint();
            }
            previewed
        };
        let base_view_items = animated.as_deref().unwrap_or(items);
        let live_view_items_owned = apply_inline_edit_live_rect(editor, base_view_items);
        let view_items = live_view_items_owned.as_deref().unwrap_or(base_view_items);
        if let Some(crate::hover_preview::HoverTarget::Transition(Some(effect))) =
            active_hover.as_ref()
        {
            let duration_ms = editor
                .session
                .course
                .slide(&editor.selection.slide)
                .and_then(|s| s.transition.as_ref())
                .map_or(600, |tr| tr.duration_ms)
                .clamp(200, 3_000);
            let play_started_at = editor.ui.hover_preview.play_started_at().unwrap_or(now);
            let dur_secs = f64::from(duration_ms) / 1000.0;
            let hold_secs = 0.8_f64;
            let cycle_secs = dur_secs + hold_secs;
            let elapsed = (now - play_started_at).max(0.0);
            let in_cycle = elapsed % cycle_secs;
            let progress = if in_cycle >= dur_secs {
                1.0_f32
            } else {
                (in_cycle / dur_secs) as f32
            };
            let gentle = editor.reduced_motion || !editor.resolved_perf_profile().marker_pulse;
            let raw_trans = coursecraft_course::Transition {
                effect: effect.clone(),
                duration_ms,
            };
            let trans = if gentle {
                coursecraft_logic::animation::reduced_motion_transition(&raw_trans)
            } else {
                raw_trans
            };
            let (prev_items, prev_bg) = editor.ui.hover_preview.prev_slide_for_transition(
                &editor.session.course,
                &editor.selection.slide,
                editor.session.revision,
            );
            coursecraft_render::paint_transition(
                &painter,
                &t,
                &trans,
                progress,
                editor.session.course.slide_size,
                theme,
                Some(prev_bg),
                prev_items,
                slide_bg,
                view_items,
                Highlight::default(),
                Some((&mut editor.media_cache, &source)),
            );
            ui.ctx().request_repaint();
        } else if show_off_slide {
            paint_with_clip(
                &painter,
                &t,
                view_items,
                Highlight::default(),
                Some((&mut editor.media_cache, &source)),
                theme,
                slide_bg,
                PaintClip::Painter,
            );
        } else {
            paint(
                &painter,
                &t,
                view_items,
                Highlight::default(),
                Some((&mut editor.media_cache, &source)),
                theme,
                slide_bg,
            );
        }

        // Dashed master-placeholder hints (and the content choice menu) sit over
        // the painted slide, under the selection handles drawn below.
        draw_placeholder_hints(
            editor,
            themed.as_deref().unwrap_or(&editor.session.course),
            &painter,
            &t,
            ui,
            hovered_border.as_deref(),
        );
        draw_placeholder_choice(editor, ui);

        // 1 px border outline around the slide
        painter.rect_stroke(
            t.slide_rect(),
            CornerRadius::ZERO,
            Stroke::new(1.0, p.border),
            StrokeKind::Outside,
        );
        if show_off_slide {
            // Keep the slide edge readable where objects straddle it.
            let canvas_luma =
                u32::from(p.canvas.r()) + u32::from(p.canvas.g()) + u32::from(p.canvas.b());
            let contrast = if canvas_luma > 382 {
                Color32::from_black_alpha(120)
            } else {
                Color32::from_white_alpha(120)
            };
            painter.rect_stroke(
                t.slide_rect(),
                CornerRadius::ZERO,
                Stroke::new(1.0, contrast),
                StrokeKind::Inside,
            );
        }

        crate::rulers::draw_grid(editor, &painter, &t);
        draw_marquee(editor, &painter, ui);
        draw_placement_preview(editor, &painter, &t, ui);
        draw_draw_preview(editor, &painter, &t, ui);
        if editor.ui.crop_edit.is_some() {
            draw_crop_overlay(editor, &painter, &t, ui);
        } else if !design_preview {
            draw_spotlight_outlines(editor, &painter, &t, ui);
            draw_handles_and_outline(editor, &painter, &t, view_items, current_pointer, ui);
            overlays::draw_table_cell_range(editor, &painter, &t, ui);
            draw_connector_sites(editor, &painter, &t, ui);
            draw_snap_guides(editor, &painter, &t, view_items, ui);
        }
        crate::rulers::show(editor, ui, &painter, &t, canvas_rect);
        if let Some(slide) = editor
            .ui
            .drag_preview
            .slide_for(editor.session.revision, &editor.selection.slide)
            .or_else(|| editor.session.course.slide(&editor.selection.slide))
        {
            let base_hidden = editor.selection.layer.is_some()
                && editor.session.course.editor.base_slide_view
                    == coursecraft_course::BaseSlideView::Hide;
            if !base_hidden
                && !design_preview
                && let Some(ref q) = slide.question
                && q.kind == QuestionKind::Hotspot
            {
                draw_hotspot_regions(editor, &painter, &t, q, ui, current_pointer);
            }
            if !base_hidden && !design_preview {
                question_items::draw(editor, view_items, &painter, &t, ui, current_pointer);
            }

            let layer_is_empty = match editor.selection.layer.as_deref() {
                Some(lid) => slide.layer(lid).is_some_and(|l| l.objects.is_empty()),
                None => slide.objects.is_empty(),
            };
            if layer_is_empty && editor.ui.placement_tool.is_none() {
                draw_empty_slide_hint(editor, ui, &t);
            }
        }

        if !comment_pins.is_empty() {
            clicked_comment_pin =
                crate::comments_panel::draw_canvas_pins(editor, ui, &painter, &comment_pins);
        }

        draw_inline_edit(editor, ui, &t);
    });
    if let Some(comment_id) = clicked_comment_pin
        && let Some(comment) = editor.session.course.comment(&comment_id).cloned()
    {
        editor.select_comment(&comment);
    }
    let scroll_offset = scroll_output.state.clamped_offset();
    if scroll_offset.x.is_finite() && scroll_offset.y.is_finite() {
        editor.ui.work_area_scroll_offset = Some(scroll_offset);
    }

    // Floating zoom HUD at bottom-right of viewport
    let shadow_mode = coursecraft_render::theme_mode(ui.ctx());
    // Background order: above the canvas (painted later) but under every
    // window and dialog, which the HUD used to cover (visual review 2026-12-13).
    Area::new(Id::unique("canvas_zoom_hud"))
        .order(egui::Order::Background)
        .fixed_pos(zoom_hud_pos)
        .show(ui.ctx(), |ui| {
            egui::Frame::NONE
                .fill(p.raised)
                .corner_radius(8)
                .stroke(Stroke::new(1.0, p.border))
                .shadow(coursecraft_render::popover_shadow(shadow_mode))
                .inner_margin(egui::Margin::symmetric(4, 2))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;

                        let minus_enabled = editor.zoom_out_level() != editor.ui.zoom;
                        if crate::widgets::icon_button_enabled_reason(
                            ui,
                            coursecraft_render::Icon::MagnifyingGlassMinus,
                            minus_enabled,
                            crate::tl!("Zoom out"),
                            crate::tl!("Already at the smallest zoom"),
                        )
                        .clicked()
                            && minus_enabled
                        {
                            editor.zoom_out();
                        }

                        let zoom_resp = zoom_value_button(ui, &editor.ui.zoom.label());
                        egui::Popup::menu(&zoom_resp).show(|ui| {
                            for z in ZoomLevel::ALL {
                                if ui
                                    .add(egui::Button::selectable(editor.ui.zoom == z, z.label()))
                                    .clicked()
                                {
                                    editor.ui.zoom = z;
                                    ui.close();
                                }
                            }
                        });

                        let plus_enabled = editor.zoom_in_level() != editor.ui.zoom;
                        if crate::widgets::icon_button_enabled_reason(
                            ui,
                            coursecraft_render::Icon::MagnifyingGlassPlus,
                            plus_enabled,
                            crate::tl!("Zoom in"),
                            crate::tl!("Already at the largest zoom"),
                        )
                        .clicked()
                            && plus_enabled
                        {
                            editor.zoom_in();
                        }
                    });
                });
        });
}

fn zoom_value_button_width(ui: &Ui, label: &str) -> f32 {
    let font = FontId::proportional(coursecraft_render::SIZE_BODY);
    let galley_w = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, Color32::PLACEHOLDER)
        .size()
        .x;
    let caret_w = ui
        .painter()
        .layout_no_wrap(
            coursecraft_render::Icon::CaretDown.codepoint().to_string(),
            FontId::new(10.0, egui::FontFamily::Name("phosphor".into())),
            Color32::PLACEHOLDER,
        )
        .size()
        .x;
    (6.0 + galley_w + 4.0 + caret_w + 4.0).max(56.0)
}

/// Quiet zoom value button: `text_secondary` at rest, `text` on hover, with a caret.
fn zoom_value_button(ui: &mut Ui, label: &str) -> egui::Response {
    let p = coursecraft_render::palette(ui.ctx());
    let font = FontId::proportional(coursecraft_render::SIZE_BODY);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, Color32::PLACEHOLDER);
    let caret = ui.painter().layout_no_wrap(
        coursecraft_render::Icon::CaretDown.codepoint().to_string(),
        FontId::new(10.0, egui::FontFamily::Name("phosphor".into())),
        p.text_secondary,
    );
    let btn_w = (6.0 + galley.size().x + 4.0 + caret.size().x + 4.0).max(56.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(btn_w, 26.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, label.to_owned()));
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        if hovered {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(coursecraft_render::RADIUS_SM as u8),
                p.hover,
            );
        }
        let color = if hovered { p.text } else { p.text_secondary };
        let text_pos = pos2(rect.left() + 6.0, rect.center().y - galley.size().y * 0.5);
        ui.painter().galley(text_pos, galley, color);

        let caret_pos = pos2(
            rect.right() - caret.size().x - 4.0,
            rect.center().y - caret.size().y * 0.5,
        );
        ui.painter().galley(caret_pos, caret, color);
    }
    resp.on_hover_text(crate::tl!("Zoom level"))
        .on_hover_cursor(CursorIcon::PointingHand)
}

/// The canvas items as they look at `playhead_ms` during timeline Play:
/// each object (and master object when `master` is `Some`) moved, scaled, faded
/// and clipped by its entrance or exit animation, and objects outside their
/// timing left out. Other non-object chrome (question rows, etc.) is kept as-is.
#[allow(clippy::too_many_arguments)]
fn animate_item_with_object(
    item: &DrawItem,
    obj: &coursecraft_course::Object,
    owner_slide: &coursecraft_course::Slide,
    owner_layer_id: Option<&str>,
    fallback_duration_ms: u32,
    slide_size: coursecraft_course::Size,
    playhead_ms: u32,
    triggered_paths: &std::collections::BTreeMap<String, Vec<coursecraft_course::MotionPath>>,
    group_id_prefix: &str,
    group_cache: &mut std::collections::HashMap<
        String,
        Option<Option<std::sync::Arc<coursecraft_render::GroupAnim>>>,
    >,
) -> Vec<DrawItem> {
    let group_anim = if let Some((group, owner)) = owner_slide.group_of_object(&obj.id)
        && group.has_animation()
    {
        let cache_key = format!("{group_id_prefix}{}", group.id);
        if let Some(cached) = group_cache.get(&cache_key) {
            match cached {
                None => return Vec::new(),
                Some(ga) => ga.clone(),
            }
        } else {
            let group_dur = owner
                .and_then(|l| owner_slide.layer(l))
                .map_or(fallback_duration_ms, |l| l.duration_ms);
            let res = owner_slide
                .group_timing(&group.id, owner)
                .zip(owner_slide.group_frame(&group.id, owner))
                .and_then(|(timing, frame)| {
                    let sample = coursecraft_logic::sample_group_animation(
                        group,
                        timing,
                        frame,
                        playhead_ms,
                        group_dur,
                        slide_size,
                    )?;
                    if sample.opacity <= 0.0 {
                        return None;
                    }
                    let ga = (sample != coursecraft_logic::ObjectSample::IDENTITY).then(|| {
                        std::sync::Arc::new(coursecraft_render::GroupAnim {
                            id: cache_key.clone(),
                            frame: egui::Rect::from_min_size(
                                egui::pos2(frame.x, frame.y),
                                egui::vec2(frame.w, frame.h),
                            ),
                            sample,
                        })
                    });
                    Some(ga)
                });
            group_cache.insert(cache_key, res.clone());
            match res {
                None => return Vec::new(),
                Some(ga) => ga,
            }
        }
    } else {
        None
    };
    let duration_ms = owner_layer_id
        .and_then(|layer| owner_slide.layer(layer))
        .map_or(fallback_duration_ms, |layer| layer.duration_ms);
    let Some(sample) =
        coursecraft_logic::sample_timed_animation(obj, playhead_ms, duration_ms, slide_size)
    else {
        return Vec::new();
    };
    // Motion paths the timeline starts (by `start_ms` or a trigger) move every part alike.
    let paths = triggered_paths.get(&obj.id).unwrap_or(&obj.motion_paths);
    let pose = coursecraft_logic::timeline_path_pose(paths, playhead_ms, obj.frame);
    let moved = |mut s: coursecraft_logic::ObjectSample| {
        s.offset.0 += pose.offset.0;
        s.offset.1 += pose.offset.1;
        s.rotation_deg += pose.rotation_deg;
        s
    };
    let sample = moved(sample);
    // By paragraph or by letter: each part gets its own sample (M46 phase 7).
    if !item.is_state_extra
        && let Some(seq) = coursecraft_logic::plays_in_parts(obj)
        && let Some(mut parts) = coursecraft_render::sequence::split_parts(item, seq)
        && let Some(samples) = coursecraft_logic::sample_timed_parts(
            obj,
            playhead_ms,
            duration_ms,
            slide_size,
            parts.len(),
        )
        && samples.len() == parts.len()
    {
        for (part, s) in parts.iter_mut().zip(samples) {
            coursecraft_render::apply_sample_to_items(std::slice::from_mut(part), &moved(s));
            if group_anim.is_some() {
                part.group_anim = group_anim.clone();
            }
        }
        parts.retain(|p| p.opacity > 0.0);
        return parts;
    }
    if sample.opacity <= 0.0 {
        return Vec::new();
    }
    let mut item = item.clone();
    coursecraft_render::apply_sample_to_items(std::slice::from_mut(&mut item), &sample);
    if group_anim.is_some() {
        item.group_anim = group_anim;
    }
    vec![item]
}

fn is_emitted_master_object(obj: &coursecraft_course::Object) -> bool {
    let f = &obj.frame;
    !matches!(obj.kind, coursecraft_course::ObjectKind::Audio { .. })
        && f.x.is_finite()
        && f.y.is_finite()
        && f.w.is_finite()
        && f.h.is_finite()
        && f.w >= 0.0
        && f.h >= 0.0
        && (f.x + f.w).is_finite()
        && (f.y + f.h).is_finite()
}

fn item_matches_master_object(item: &DrawItem, obj: &coursecraft_course::Object) -> bool {
    (item.rect.min.x - obj.frame.x).abs() < 0.5
        && (item.rect.min.y - obj.frame.y).abs() < 0.5
        && (item.rect.width() - obj.frame.w).abs() < 0.5
        && (item.rect.height() - obj.frame.h).abs() < 0.5
}

/// Spotlight `object`'s veil at `playhead_ms`, from its authoring placeholder `item`;
/// `None` outside its timing. A spotlight hidden at start draws faintly, as other hidden
/// objects draw dimmed.
fn timeline_spotlight_item(
    item: &DrawItem,
    object: &str,
    slide: &coursecraft_course::Slide,
    slide_size: coursecraft_course::Size,
    playhead_ms: u32,
) -> Option<DrawItem> {
    let (obj, layer) = slide.object(object)?;
    let sample =
        coursecraft_logic::spotlight_timed_sample(slide, layer, obj, slide_size, playhead_ms)?;
    let mut item = item.clone();
    if let Visual::Spotlight { sample: s, .. } = &mut item.visual {
        *s = sample;
    }
    item.opacity = if obj.start_state() == "hidden" {
        0.5
    } else {
        1.0
    };
    Some(item)
}

pub(crate) fn timeline_animated_items(
    items: &[DrawItem],
    slide: &coursecraft_course::Slide,
    masters: &[&coursecraft_course::Slide],
    slide_size: coursecraft_course::Size,
    playhead_ms: u32,
) -> Vec<DrawItem> {
    let mut group_cache: std::collections::HashMap<
        String,
        Option<Option<std::sync::Arc<coursecraft_render::GroupAnim>>>,
    > = std::collections::HashMap::new();
    let slide_paths = coursecraft_logic::timeline_triggered_paths(slide);
    let master_paths: Vec<_> = masters
        .iter()
        .map(|m| coursecraft_logic::timeline_triggered_paths(m))
        .collect();
    let no_paths = std::collections::BTreeMap::new();
    // The masters draw bottom first (parent, then layout), each emitting its objects in
    // order before the slide's own items; walk them with one cursor per master in turn.
    let mut master_idx = 0usize;
    let mut master_cursor = 0usize;
    let mut in_master_prefix = !masters.is_empty();
    items
        .iter()
        .flat_map(|item| {
            // The veil shows only inside the spotlight's timing, sampled at the playhead.
            if let Visual::Spotlight { object, .. } = &item.visual {
                in_master_prefix = false;
                return timeline_spotlight_item(item, object, slide, slide_size, playhead_ms)
                    .into_iter()
                    .collect();
            }
            if let Hit::Object(id) = &item.hit {
                in_master_prefix = false;
                let Some((obj, layer_id)) = slide.object(id) else {
                    return vec![item.clone()];
                };
                return animate_item_with_object(
                    item,
                    obj,
                    slide,
                    layer_id,
                    slide.duration_ms,
                    slide_size,
                    playhead_ms,
                    &slide_paths,
                    "",
                    &mut group_cache,
                );
            }
            if in_master_prefix {
                if item.hit == Hit::None {
                    // The next emitted object, moving on to the next master when this
                    // one has none left.
                    let mut next = None;
                    while let Some(master_slide) = masters.get(master_idx).copied() {
                        while let Some(obj) = master_slide.objects.get(master_cursor) {
                            if is_emitted_master_object(obj) {
                                break;
                            }
                            master_cursor += 1;
                        }
                        if let Some(obj) = master_slide.objects.get(master_cursor) {
                            next = Some((master_slide, obj));
                            break;
                        }
                        master_idx += 1;
                        master_cursor = 0;
                    }
                    if let Some((master_slide, obj)) = next
                        && item_matches_master_object(item, obj)
                    {
                        master_cursor += 1;
                        if obj.initial_state == "hidden" {
                            return Vec::new();
                        }
                        return animate_item_with_object(
                            item,
                            obj,
                            master_slide,
                            None,
                            slide.duration_ms,
                            slide_size,
                            playhead_ms,
                            master_paths.get(master_idx).unwrap_or(&no_paths),
                            "master:",
                            &mut group_cache,
                        );
                    }
                }
                in_master_prefix = false;
            }
            vec![item.clone()]
        })
        .collect()
}

fn build_hover_override<'a>(
    course: &'a coursecraft_course::Course,
    target: Option<&'a crate::hover_preview::HoverTarget>,
    local_style: &'a mut Option<coursecraft_course::NamedTextStyle>,
) -> coursecraft_render::AuthoringPreviewOverride<'a> {
    use crate::hover_preview::HoverTarget;
    let mut ov = coursecraft_render::AuthoringPreviewOverride::default();
    let Some(target) = target else {
        return ov;
    };
    match target {
        // Drawn from `HoverPreviewState::themed_course` instead.
        HoverTarget::Theme { .. }
        | HoverTarget::PackTheme { .. }
        | HoverTarget::ThemeFonts { .. }
        | HoverTarget::SlideDesign { .. } => {}
        HoverTarget::TextStyle { style_id, objects } => {
            *local_style = coursecraft_course::text_style_by_id(course, style_id);
            if let Some(style) = local_style.as_ref() {
                ov.text_style = Some((style, objects.as_slice()));
            }
        }
        HoverTarget::SlideLayout(master_id) => {
            ov.master = Some(master_id.as_deref());
        }
        HoverTarget::Transition(_) => {}
    }
    ov
}

fn keyboard_context_slide_pos(editor: &Editor, t: &SlideTransform) -> egui::Pos2 {
    if let Some(slide) = editor.session.course.slide(&editor.selection.slide) {
        if let Some(id) = &editor.ui.selected_placeholder
            && let Some(ph) = editor
                .session
                .course
                .slide_placeholders(slide)
                .into_iter()
                .find(|o| o.id == *id)
        {
            return egui::pos2(ph.frame.x + ph.frame.w * 0.5, ph.frame.y + ph.frame.h * 0.5);
        }
        let ids = editor.selection.ids();
        let mut union: Option<egui::Rect> = None;
        for id in &ids {
            if let Some((obj, _)) = slide.object(id) {
                let r = egui::Rect::from_min_size(
                    egui::pos2(obj.frame.x, obj.frame.y),
                    egui::vec2(obj.frame.w, obj.frame.h),
                );
                union = Some(match union {
                    Some(prev) => prev.union(r),
                    None => r,
                });
            }
        }
        if let Some(rect) = union {
            return rect.center();
        }
    }
    t.to_slide_pos(t.slide_rect().center())
}
