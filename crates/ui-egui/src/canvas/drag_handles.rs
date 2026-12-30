//! Drag, resize, placement, and crop mechanics on the canvas.

use super::hit_test::{
    HANDLE_HIT_PX, frames_bbox, frames_rotated_bbox, get_handle_centers, handle_cursor,
    handle_on_line, is_linked_spotlight, is_locked, pick_object, pick_state_extra,
    rotate_handle_center, rotated_handle_centers, selected_state_extra_geometry, selection_frames,
    slide_space_rect, snap_targets, table_border_hit, world_to_extra_frame,
    world_to_extra_rotation,
};
use super::inline_edit::{measure_point_text_box_size, start_inline_edit};
use super::path_edit::{connector_snap, snap_45};
use super::screen_rect_to_slide;
use crate::{Editor, PlacementTool};
use coursecraft_course::{ObjectKind, Point, QuestionKind, ShapeKind, shape_info, shape_label};
use coursecraft_render::{DrawItem, Hit, SlideTransform, Visual};
use egui::{Color32, CursorIcon, Pos2, Rect, Stroke, Ui, pos2, vec2};
use serde_json::Value as Json;

/// Which of the 8 resize handles on the selection outline is being dragged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizeHandle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

/// Drag operation on the canvas.
#[derive(Debug, Clone, PartialEq)]
pub enum DragOp {
    Move,
    Resize {
        handle: ResizeHandle,
        rotation: f32,
    },
    Rotate {
        centre: Pos2,
        start_angle: f32,
        orig_rotation: f32,
    },
    StateExtraMove,
    StateExtraResize {
        handle: ResizeHandle,
        rotation: f32,
    },
    StateExtraRotate {
        centre: Pos2,
        start_angle: f32,
        orig_rotation: f32,
    },
    Marquee,
    RegionMove,
    RegionResize(ResizeHandle),
    MotionPathPoint {
        path_id: String,
        point_index: usize,
        orig_points: Vec<coursecraft_course::Point>,
        relative: bool,
        obj_origin: Pos2,
        press_offset: egui::Vec2,
    },
    /// Bending one segment of a motion path (`motion_handles`). `origin` is the slide position
    /// of the path's `{0, 0}`.
    MotionPathBend {
        path_id: String,
        segment: usize,
        handle: coursecraft_course::BendHandle,
        origin: Pos2,
        press_offset: egui::Vec2,
    },
    Adjust {
        index: usize,
        original: Vec<f32>,
        press_offset: egui::Vec2,
    },
    /// Dragging one point of a path (an end handle or a point-edit handle).
    PathPoint {
        index: usize,
        original: Vec<coursecraft_course::PathPoint>,
        two_point: bool,
        press_offset: egui::Vec2,
    },
    /// Dragging an inner table column (`column` true) or row border.
    TableBorder {
        column: bool,
        before: usize,
        original: Vec<f32>,
    },
    /// Dragging across a selected table's cells: a range from `anchor`. The
    /// selection only changes once the pointer leaves the `pressed` cell.
    TableCells {
        anchor: (usize, usize),
        pressed: (usize, usize),
    },
}

/// Active drag state on the canvas.
#[derive(Debug, Clone)]
pub struct CanvasDrag {
    pub op: DragOp,
    pub object_id: String,
    pub orig_frame: Rect,
    pub start_screen: Pos2,
    /// Original frames of every object being moved or resized.
    pub frames: Vec<(String, Rect)>,
    /// True when Alt was held at move-drag start (duplicates on drop).
    pub alt_duplicate: bool,
}

/// An in-progress drag that sizes a new object before it is placed.
///
/// The press point is kept in slide units, so a window resize mid-drag only
/// changes the screen mapping, not where the frame started.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacementDrag {
    /// Press point in slide coordinates; the frame grows from here.
    pub start_slide: Pos2,
    /// The frame a release would create, in slide units, clamped to the slide.
    pub frame: Rect,
}

/// Resize `orig` by `delta` on `handle`, keeping the opposite edge or corner
/// still in local coordinates.
fn resize_frame(orig: Rect, handle: ResizeHandle, delta: egui::Vec2, shift: bool) -> Rect {
    let moves_left = matches!(
        handle,
        ResizeHandle::TopLeft | ResizeHandle::Left | ResizeHandle::BottomLeft
    );
    let moves_right = matches!(
        handle,
        ResizeHandle::TopRight | ResizeHandle::Right | ResizeHandle::BottomRight
    );
    let moves_top = matches!(
        handle,
        ResizeHandle::TopLeft | ResizeHandle::Top | ResizeHandle::TopRight
    );
    let moves_bottom = matches!(
        handle,
        ResizeHandle::BottomLeft | ResizeHandle::Bottom | ResizeHandle::BottomRight
    );
    let mut min = orig.min;
    let mut max = orig.max;
    if moves_left {
        min.x = (orig.min.x + delta.x).min(orig.max.x - 4.0);
    }
    if moves_right {
        max.x = (orig.max.x + delta.x).max(orig.min.x + 4.0);
    }
    if moves_top {
        min.y = (orig.min.y + delta.y).min(orig.max.y - 4.0);
    }
    if moves_bottom {
        max.y = (orig.max.y + delta.y).max(orig.min.y + 4.0);
    }
    let raw = Rect::from_min_max(min, max);
    if shift {
        aspect_bbox(orig, raw, handle)
    } else {
        raw
    }
}

/// The local point that must stay still while `handle` is dragged.
fn resize_anchor(orig: Rect, handle: ResizeHandle) -> Pos2 {
    let x = match handle {
        ResizeHandle::TopLeft | ResizeHandle::Left | ResizeHandle::BottomLeft => orig.max.x,
        ResizeHandle::TopRight | ResizeHandle::Right | ResizeHandle::BottomRight => orig.min.x,
        ResizeHandle::Top | ResizeHandle::Bottom => orig.center().x,
    };
    let y = match handle {
        ResizeHandle::TopLeft | ResizeHandle::Top | ResizeHandle::TopRight => orig.max.y,
        ResizeHandle::BottomLeft | ResizeHandle::Bottom | ResizeHandle::BottomRight => orig.min.y,
        ResizeHandle::Left | ResizeHandle::Right => orig.center().y,
    };
    pos2(x, y)
}

/// A rotated object resizes in its own axes. The drag delta is rotated back into
/// frame space, then the result is translated so the opposite edge or corner
/// stays fixed in slide space.
fn resize_frame_rotated(
    orig: Rect,
    handle: ResizeHandle,
    slide_delta: egui::Vec2,
    shift: bool,
    rotation: f32,
) -> Rect {
    let radians = if rotation.is_finite() {
        -rotation.to_radians()
    } else {
        0.0
    };
    let (sin, cos) = radians.sin_cos();
    let local_delta = vec2(
        slide_delta.x * cos - slide_delta.y * sin,
        slide_delta.x * sin + slide_delta.y * cos,
    );
    let raw = resize_frame(orig, handle, local_delta, shift);
    if rotation == 0.0 || !rotation.is_finite() {
        return raw;
    }
    let anchor = resize_anchor(orig, handle);
    let old_anchor = coursecraft_render::rotate_point(anchor, orig.center(), rotation);
    let new_anchor = coursecraft_render::rotate_point(anchor, raw.center(), rotation);
    let correction = old_anchor - new_anchor;
    Rect::from_min_size(raw.min + correction, raw.size())
}

fn custom_state_frame_and_scale(
    editor: &Editor,
    session: &crate::ui_state::StateEditSession,
) -> Option<(Rect, f32)> {
    let slide = editor.session.course.slide(&session.slide_id)?;
    let (obj, _) = slide.object(&session.object_id)?;
    let rf = obj.resolved_frame(&session.state_name);
    let scale = obj
        .states
        .iter()
        .find(|s| s.name == session.state_name)
        .and_then(|s| s.scale)
        .map_or(1.0, coursecraft_course::clamp_state_scale);
    Some((
        Rect::from_min_size(pos2(rf.x, rf.y), vec2(rf.w, rf.h)),
        scale,
    ))
}

fn scale_rect_around_center(rect: Rect, scale: f32) -> Rect {
    if (scale - 1.0).abs() <= f32::EPSILON {
        return rect;
    }
    Rect::from_center_size(rect.center(), rect.size() * scale)
}

pub(super) fn compute_drag_frame(
    drag: &CanvasDrag,
    curr_screen: Pos2,
    shift: bool,
    scale: f32,
) -> Rect {
    let delta_x = (curr_screen.x - drag.start_screen.x) / scale;
    let delta_y = (curr_screen.y - drag.start_screen.y) / scale;

    match drag.op {
        DragOp::Move | DragOp::RegionMove | DragOp::StateExtraMove => {
            let (dx, dy) = if shift {
                if delta_x.abs() >= delta_y.abs() {
                    (delta_x, 0.0)
                } else {
                    (0.0, delta_y)
                }
            } else {
                (delta_x, delta_y)
            };
            Rect::from_min_size(
                pos2(drag.orig_frame.min.x + dx, drag.orig_frame.min.y + dy),
                drag.orig_frame.size(),
            )
        }
        DragOp::Resize { handle, rotation } | DragOp::StateExtraResize { handle, rotation } => {
            resize_frame_rotated(
                drag.orig_frame,
                handle,
                vec2(delta_x, delta_y),
                shift,
                rotation,
            )
        }
        DragOp::RegionResize(handle) => {
            resize_frame(drag.orig_frame, handle, vec2(delta_x, delta_y), shift)
        }
        DragOp::Rotate { .. }
        | DragOp::StateExtraRotate { .. }
        | DragOp::MotionPathPoint { .. }
        | DragOp::MotionPathBend { .. }
        | DragOp::Adjust { .. }
        | DragOp::PathPoint { .. }
        | DragOp::TableBorder { .. }
        | DragOp::TableCells { .. }
        | DragOp::Marquee => drag.orig_frame,
    }
}

pub(super) fn scale_frames(
    orig_bbox: Rect,
    new_bbox: Rect,
    frames: &[(String, Rect)],
) -> Vec<(String, Rect)> {
    let bw = orig_bbox.width();
    let bh = orig_bbox.height();
    if !bw.is_finite() || !bh.is_finite() || bw.abs() < 0.001 || bh.abs() < 0.001 {
        return frames.to_vec();
    }
    let sx = new_bbox.width() / bw;
    let sy = new_bbox.height() / bh;
    if !sx.is_finite() || !sy.is_finite() {
        return frames.to_vec();
    }
    frames
        .iter()
        .map(|(id, frame)| {
            let x = new_bbox.min.x + (frame.min.x - orig_bbox.min.x) * sx;
            let y = new_bbox.min.y + (frame.min.y - orig_bbox.min.y) * sy;
            let w = (frame.width() * sx).max(4.0);
            let h = (frame.height() * sy).max(4.0);
            let rect = if x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite() {
                Rect::from_min_size(pos2(x, y), vec2(w, h))
            } else {
                *frame
            };
            (id.clone(), rect)
        })
        .collect()
}

/// Keep the original proportions while resizing with Shift. A corner follows
/// whichever direction changed more and keeps the opposite corner still. A side
/// handle keeps the opposite side still and grows evenly along that side.
fn aspect_bbox(orig: Rect, new: Rect, handle: ResizeHandle) -> Rect {
    let ow = orig.width();
    let oh = orig.height();
    if !ow.is_finite() || !oh.is_finite() || ow.abs() < 0.001 || oh.abs() < 0.001 {
        return new;
    }
    let sx = new.width() / ow;
    let sy = new.height() / oh;
    if !sx.is_finite() || !sy.is_finite() {
        return new;
    }
    let scale = match handle {
        ResizeHandle::Left | ResizeHandle::Right => sx,
        ResizeHandle::Top | ResizeHandle::Bottom => sy,
        _ if (sx - 1.0).abs() >= (sy - 1.0).abs() => sx,
        _ => sy,
    };
    let scale = scale.max(0.001);
    let w = (ow * scale).max(4.0);
    let h = (oh * scale).max(4.0);
    let x = match handle {
        ResizeHandle::TopLeft | ResizeHandle::Left | ResizeHandle::BottomLeft => orig.max.x - w,
        ResizeHandle::Top | ResizeHandle::Bottom => orig.center().x - w * 0.5,
        _ => orig.min.x,
    };
    let y = match handle {
        ResizeHandle::TopLeft | ResizeHandle::Top | ResizeHandle::TopRight => orig.max.y - h,
        ResizeHandle::Left | ResizeHandle::Right => orig.center().y - h * 0.5,
        _ => orig.min.y,
    };
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}

/// Test hook: resizing a rotated frame keeps the opposite corner in slide space.
#[cfg(test)]
pub(crate) fn rotated_resize_for_test(
    orig: Rect,
    handle: ResizeHandle,
    delta: egui::Vec2,
    shift: bool,
    rotation: f32,
) -> Rect {
    resize_frame_rotated(orig, handle, delta, shift, rotation)
}

/// Test hook: the frame a Shift+drag of `handle` by `delta` slide pixels gives.
#[cfg(test)]
pub(crate) fn shift_resize_for_test(orig: Rect, handle: ResizeHandle, delta: egui::Vec2) -> Rect {
    let min = pos2(
        if matches!(
            handle,
            ResizeHandle::TopLeft | ResizeHandle::Left | ResizeHandle::BottomLeft
        ) {
            orig.min.x + delta.x
        } else {
            orig.min.x
        },
        if matches!(
            handle,
            ResizeHandle::TopLeft | ResizeHandle::Top | ResizeHandle::TopRight
        ) {
            orig.min.y + delta.y
        } else {
            orig.min.y
        },
    );
    let max = pos2(
        if matches!(
            handle,
            ResizeHandle::TopRight | ResizeHandle::Right | ResizeHandle::BottomRight
        ) {
            orig.max.x + delta.x
        } else {
            orig.max.x
        },
        if matches!(
            handle,
            ResizeHandle::BottomLeft | ResizeHandle::Bottom | ResizeHandle::BottomRight
        ) {
            orig.max.y + delta.y
        } else {
            orig.max.y
        },
    );
    aspect_bbox(orig, Rect::from_min_max(min, max), handle)
}

/// Movement in screen points below which a press is a click, not a drag.
pub(super) const PLACEMENT_CLICK_SLOP: f32 = 4.0;
/// Smallest frame a placement drag creates, in slide units.
const PLACEMENT_MIN_SIZE: f32 = 8.0;

pub(super) fn finite_pos(pos: Pos2) -> bool {
    pos.x.is_finite() && pos.y.is_finite()
}

pub(super) fn finite_rect(rect: Rect) -> bool {
    [rect.min.x, rect.min.y, rect.max.x, rect.max.y]
        .iter()
        .all(|value| value.is_finite())
}

/// The default placement size for a shape kind.
fn shape_size(kind: ShapeKind) -> (f32, f32) {
    match shape_info(kind) {
        Some(info) if info.tall => (120.0, 200.0),
        Some(info) if info.square => (160.0, 160.0),
        _ => (200.0, 120.0),
    }
}

fn default_state_extra_shape_kind_json(editor: &Editor, kind: ShapeKind) -> Json {
    let mut obj = serde_json::json!({
        "type": "shape",
        "shape": kind,
        "fill": editor
            .session
            .course
            .editor
            .default_shape
            .as_ref()
            .map_or("#D0D7DE", |ds| ds.fill.0.as_str()),
    });
    if let Some(ds) = &editor.session.course.editor.default_shape {
        if let Some(fill_style) = &ds.fill_style {
            obj["fill_style"] = serde_json::json!(fill_style);
        }
        if let Some(outline) = &ds.outline {
            obj["outline"] = serde_json::json!(outline);
        }
    }
    obj
}

fn apply_default_shape_visuals(editor: &Editor, target: &mut Json) {
    if let Some(ds) = &editor.session.course.editor.default_shape {
        if (ds.opacity - 1.0).abs() > f32::EPSILON {
            target["opacity"] = serde_json::json!(ds.opacity);
        }
        if let Some(shadow) = &ds.shadow {
            target["shadow"] = serde_json::json!(shadow);
        }
        if let Some(glow) = &ds.glow {
            target["glow"] = serde_json::json!(glow);
        }
    }
}

fn default_shape_kind_json(editor: &Editor, kind: ShapeKind) -> Json {
    let mut obj = default_state_extra_shape_kind_json(editor, kind);
    if let Some(ds) = &editor.session.course.editor.default_shape {
        if let Some(reflection) = &ds.reflection {
            obj["reflection"] = serde_json::json!(reflection);
        }
        if let Some(soft_edge) = ds.soft_edge {
            obj["soft_edge"] = serde_json::json!(soft_edge);
        }
        if let Some(effect_3d) = &ds.effect_3d {
            obj["effect_3d"] = serde_json::json!(effect_3d);
        }
    }
    obj
}

/// The kind and default size a placement tool creates.
fn placement_kind_and_size(editor: &Editor, tool: &PlacementTool) -> (Json, (f32, f32)) {
    match tool {
        PlacementTool::TextBox => (
            serde_json::json!({
                "type": "text",
                "text": "",
                "autofit": "grow",
                "style": {
                    "color": editor.session.course.theme.text.0,
                }
            }),
            (300.0, 60.0),
        ),
        PlacementTool::Button => (
            serde_json::json!({
                "type": "button",
                "label": "Button",
                "fill": editor.session.course.theme.accent.0,
            }),
            (200.0, 56.0),
        ),
        PlacementTool::Shape(kind) => (default_shape_kind_json(editor, *kind), shape_size(*kind)),
        PlacementTool::Spotlight(kind) => (
            serde_json::json!({
                "type": "spotlight",
                "shape": kind,
            }),
            shape_size(*kind),
        ),
        PlacementTool::Hotspot(shape) => (
            serde_json::json!({
                "type": "hotspot",
                "shape": shape,
            }),
            (160.0, 100.0),
        ),
        PlacementTool::Draw(_) => (
            serde_json::json!({
                "type": "path",
                "points": [{"x": 0.0, "y": 0.5}, {"x": 1.0, "y": 0.5}],
                "outline": {"color": editor.session.course.theme.text.0, "width": 2.0},
            }),
            (160.0, 1.0),
        ),
        PlacementTool::Image { src, natural_size } => {
            let slide_size = editor.session.course.slide_size;
            let (slide_w, slide_h) = (slide_size.w as f32, slide_size.h as f32);
            let (w, h) = crate::placed_picture_size(*natural_size, (slide_w, slide_h));
            let (w, h) = (w.max(PLACEMENT_MIN_SIZE), h.max(PLACEMENT_MIN_SIZE));
            (
                serde_json::json!({
                    "type": "image",
                    "src": src,
                    "alt": ""
                }),
                (w, h),
            )
        }
        PlacementTool::Audio { src } => (
            serde_json::json!({
                "type": "audio",
                "src": src,
                "autoplay": true,
            }),
            (48.0, 48.0),
        ),
        PlacementTool::Video { src } => (
            serde_json::json!({
                "type": "video",
                "src": src,
                "autoplay": true,
            }),
            (640.0, 360.0),
        ),
        PlacementTool::Lottie { src, natural_size } => {
            let slide_size = editor.session.course.slide_size;
            let (slide_w, slide_h) = (slide_size.w as f32, slide_size.h as f32);
            let (mut w, mut h) = *natural_size;
            if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
                w = 320.0;
                h = 180.0;
            }
            if (w > slide_w || h > slide_h) && slide_w > 0.0 && slide_h > 0.0 {
                let scale = (slide_w / w).min(slide_h / h);
                w = (w * scale).round().max(PLACEMENT_MIN_SIZE);
                h = (h * scale).round().max(PLACEMENT_MIN_SIZE);
            }
            (
                serde_json::json!({
                    "type": "lottie",
                    "src": src,
                }),
                (w, h),
            )
        }
    }
}

/// Whether a selection box drawn from `start` to `end` takes only what is fully inside it.
/// Drawn upwards it does; drawn downwards, or level, it takes everything it touches.
pub(super) fn marquee_inside_only(start: Pos2, end: Pos2) -> bool {
    end.y < start.y
}

/// The aspect ratio a drag is held to, if any.
///
/// Images always keep their natural ratio, as crop mode does. Shift squares
/// shapes and audio, fixes video at 16:9, and holds text and buttons to their
/// default ratio.
fn placement_aspect(tool: &PlacementTool, shift: bool) -> Option<f32> {
    fn ratio(w: f32, h: f32) -> Option<f32> {
        if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 {
            Some(w / h)
        } else {
            None
        }
    }
    match tool {
        PlacementTool::Image { natural_size, .. } | PlacementTool::Lottie { natural_size, .. } => {
            ratio(natural_size.0, natural_size.1)
        }
        PlacementTool::Video { .. } if shift => ratio(16.0, 9.0),
        PlacementTool::Shape(kind) | PlacementTool::Spotlight(kind) if shift => {
            let (w, h) = shape_size(*kind);
            ratio(w, h)
        }
        PlacementTool::Hotspot(_) if shift => Some(1.0),
        PlacementTool::Audio { .. } if shift => Some(1.0),
        PlacementTool::TextBox if shift => ratio(300.0, 60.0),
        PlacementTool::Button if shift => ratio(200.0, 56.0),
        _ => None,
    }
}

/// Build the frame a drag from `start` to `end` creates.
///
/// Both points are clamped to the slide. The frame keeps at least
/// [`PLACEMENT_MIN_SIZE`] on each axis when the slide has room, and stays
/// inside the slide even when the pointer goes outside it. A `ratio` makes the
/// frame keep that width-to-height ratio.
fn placement_frame_from_drag(
    start: Pos2,
    end: Pos2,
    slide: Rect,
    ratio: Option<f32>,
) -> Option<Rect> {
    if !finite_pos(start) || !finite_pos(end) || !finite_rect(slide) {
        return None;
    }
    let slide_w = slide.width();
    let slide_h = slide.height();
    if slide_w <= 0.0 || slide_h <= 0.0 {
        return None;
    }

    let min_x = PLACEMENT_MIN_SIZE.min(slide_w);
    let min_y = PLACEMENT_MIN_SIZE.min(slide_h);
    let start_x = start.x.clamp(slide.min.x, slide.max.x);
    let start_y = start.y.clamp(slide.min.y, slide.max.y);
    let end_x = end.x.clamp(slide.min.x, slide.max.x);
    let end_y = end.y.clamp(slide.min.y, slide.max.y);

    let sign_x = if end_x < start_x { -1.0 } else { 1.0 };
    let sign_y = if end_y < start_y { -1.0 } else { 1.0 };

    // Move the anchor inward when it sits too close to the edge for a frame
    // that respects both the minimum size and the slide bounds.
    let anchor_x = if sign_x > 0.0 {
        start_x.min(slide.max.x - min_x)
    } else {
        start_x.max(slide.min.x + min_x)
    };
    let anchor_y = if sign_y > 0.0 {
        start_y.min(slide.max.y - min_y)
    } else {
        start_y.max(slide.min.y + min_y)
    };
    let avail_w = if sign_x > 0.0 {
        slide.max.x - anchor_x
    } else {
        anchor_x - slide.min.x
    };
    let avail_h = if sign_y > 0.0 {
        slide.max.y - anchor_y
    } else {
        anchor_y - slide.min.y
    };
    if !avail_w.is_finite() || !avail_h.is_finite() || avail_w <= 0.0 || avail_h <= 0.0 {
        return None;
    }

    let raw_w = (end_x - start_x).abs();
    let raw_h = (end_y - start_y).abs();
    let (w, h) = if let Some(aspect) = ratio.filter(|value| value.is_finite() && *value > 0.0) {
        // Choose one uniform scale from whichever drag dimension is larger.
        let mut w = raw_w
            .max(raw_h * aspect)
            .max(min_x)
            .max(min_y * aspect)
            .max(0.0);
        let mut h = w / aspect;
        let fit = (avail_w / w).min(avail_h / h).min(1.0);
        if !fit.is_finite() || fit <= 0.0 {
            return None;
        }
        w *= fit;
        h *= fit;
        (w, h)
    } else {
        (
            raw_w.max(min_x).min(avail_w).max(0.0),
            raw_h.max(min_y).min(avail_h).max(0.0),
        )
    };
    if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
        return None;
    }

    let frame = Rect::from_two_pos(
        pos2(anchor_x, anchor_y),
        pos2(anchor_x + sign_x * w, anchor_y + sign_y * h),
    );
    if !finite_rect(frame) {
        return None;
    }
    Some(frame)
}

/// The centered default frame a plain click creates.
fn default_placement_frame(editor: &Editor, slide_pos: Pos2, w: f32, h: f32) -> Rect {
    let slide_size = editor.session.course.slide_size;
    let slide_w = slide_size.w.max(1) as f32;
    let slide_h = slide_size.h.max(1) as f32;
    let w = if w.is_finite() && w > 0.0 {
        w
    } else {
        PLACEMENT_MIN_SIZE
    };
    let h = if h.is_finite() && h > 0.0 {
        h
    } else {
        PLACEMENT_MIN_SIZE
    };
    if editor.ui.prefs.show_off_slide_objects
        && !slide_space_rect(editor).contains(slide_pos)
        && finite_pos(slide_pos)
    {
        let limit = coursecraft_course::MAX_OBJECT_FRAME_SIZE;
        let size = vec2(w.min(limit), h.min(limit));
        let origin = (slide_pos - size * 0.5).clamp(pos2(-limit, -limit), pos2(limit, limit));
        return Rect::from_min_size(origin, size);
    }
    let pos_x = if slide_pos.x.is_finite() {
        slide_pos.x
    } else {
        0.0
    };
    let pos_y = if slide_pos.y.is_finite() {
        slide_pos.y
    } else {
        0.0
    };
    let x = if w <= slide_w {
        (pos_x - w / 2.0).round().clamp(0.0, slide_w - w)
    } else {
        0.0
    };
    let y = if h <= slide_h {
        (pos_y - h / 2.0).round().clamp(0.0, slide_h - h)
    } else {
        0.0
    };
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}

/// Put a picture, audio, video or animation on the slide without a click:
/// the size a click would give it, centred on `at` (slide space) or on the
/// slide, kept inside the slide, selected afterwards, one undo step. Returns
/// the frame it asked for.
pub(crate) fn place_media_now(editor: &mut Editor, tool: PlacementTool, at: Option<Pos2>) -> Rect {
    let slide = slide_space_rect(editor);
    let (_, (w, h)) = placement_kind_and_size(editor, &tool);
    let centre = at
        .filter(|p| {
            finite_pos(*p) && (editor.ui.prefs.show_off_slide_objects || slide.contains(*p))
        })
        .unwrap_or_else(|| slide.center());
    let frame = default_placement_frame(editor, centre, w, h);
    place_object(editor, &tool, frame, true);
    frame
}

/// A fresh default name for a new shape, `Right arrow 1` style.
fn next_shape_name(editor: &Editor, kind: ShapeKind) -> String {
    crate::toolbar::next_object_name(editor, shape_label(kind))
}

/// Fitted initial frame for clicking with the Text box tool, anchored at the
/// click point vertically centred on the single line.
fn point_text_click_frame(editor: &Editor, ctx: &egui::Context, slide_pos: Pos2) -> Rect {
    let style = coursecraft_course::TextStyle {
        color: editor.session.course.theme.text.clone(),
        wrap: false,
        ..coursecraft_course::TextStyle::default()
    };
    let (w, h) =
        measure_point_text_box_size(ctx, "Text", &style, &[], &[], &editor.session.course.theme);
    if editor.ui.prefs.show_off_slide_objects && !slide_space_rect(editor).contains(slide_pos) {
        return default_placement_frame(editor, slide_pos, w, h);
    }
    let slide_size = editor.session.course.slide_size;
    let slide_w = slide_size.w.max(1) as f32;
    let slide_h = slide_size.h.max(1) as f32;
    let pos_x = if slide_pos.x.is_finite() {
        slide_pos.x
    } else {
        0.0
    };
    let pos_y = if slide_pos.y.is_finite() {
        slide_pos.y
    } else {
        0.0
    };
    let x = if w <= slide_w {
        pos_x.round().clamp(0.0, slide_w - w)
    } else {
        0.0
    };
    let y = if h <= slide_h {
        (pos_y - h * 0.5).round().clamp(0.0, slide_h - h)
    } else {
        0.0
    };
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}

/// Insert a point text box at the mouse pointer (when over the canvas) or at
/// the centre of the slide, then start typing in it immediately.
pub(crate) fn insert_text_box_at_pointer_or_center(editor: &mut Editor, ctx: &egui::Context) {
    if editor.selection.slide.is_empty() || editor.ui.story_view {
        return;
    }
    editor.ui.placement_tool = None;
    let pointer = ctx.input(|i| i.pointer.hover_pos().or(i.pointer.latest_pos()));
    let frame = if let Some(p) = pointer
        && let Some(canvas_rect) = editor.ui.last_canvas_rect
        && canvas_rect.contains(p)
        && let Some(slide_rect) = editor.ui.last_slide_rect
        && (editor.ui.prefs.show_off_slide_objects || slide_rect.contains(p))
        && let Some(t) = SlideTransform::fit(slide_rect, editor.session.course.slide_size)
    {
        let slide_pos = t.to_slide_pos(p);
        point_text_click_frame(editor, ctx, slide_pos)
    } else {
        let slide_size = editor.session.course.slide_size;
        let slide_w = slide_size.w.max(1) as f32;
        let slide_h = slide_size.h.max(1) as f32;
        let size = point_text_click_frame(editor, ctx, pos2(0.0, 0.0)).size();
        let x = if size.x <= slide_w {
            (slide_w * 0.5 - size.x * 0.5)
                .round()
                .clamp(0.0, slide_w - size.x)
        } else {
            0.0
        };
        let y = if size.y <= slide_h {
            (slide_h * 0.5 - size.y * 0.5)
                .round()
                .clamp(0.0, slide_h - size.y)
        } else {
            0.0
        };
        Rect::from_min_size(pos2(x, y), size)
    };
    place_object(editor, &PlacementTool::TextBox, frame, true);
}

/// Create the object with `frame` through the same command a click uses.
fn place_object(editor: &mut Editor, tool: &PlacementTool, frame: Rect, is_click: bool) {
    let is_point_text = is_click && matches!(tool, PlacementTool::TextBox);
    if let Some(session) = editor.editing_custom_state().cloned() {
        let Some((extra_frame, extra_rot)) = editor
            .session
            .course
            .slide(&session.slide_id)
            .and_then(|s| s.object(&session.object_id))
            .map(|(parent, _)| {
                (
                    world_to_extra_frame(parent, &session.state_name, frame),
                    world_to_extra_rotation(parent, &session.state_name, 0.0),
                )
            })
        else {
            return;
        };
        let (kind, extra_name) = match tool {
            PlacementTool::TextBox => (
                if is_point_text {
                    serde_json::json!({
                        "type": "text",
                        "text": "Text",
                        "point_text": true,
                        "style": {
                            "color": editor.session.course.theme.text.0,
                            "wrap": false,
                        }
                    })
                } else {
                    serde_json::json!({
                        "type": "text",
                        "text": "Text",
                        "autofit": "grow",
                        "style": {
                            "color": editor.session.course.theme.text.0,
                        }
                    })
                },
                "Text".to_owned(),
            ),
            PlacementTool::Shape(kind) => (
                default_state_extra_shape_kind_json(editor, *kind),
                shape_label(*kind).to_owned(),
            ),
            PlacementTool::Image { src, .. } => (
                serde_json::json!({
                    "type": "image",
                    "src": src,
                    "alt": "",
                }),
                "Image".to_owned(),
            ),
            _ => return,
        };
        let mut params = serde_json::json!({
            "slide": session.slide_id,
            "object": session.object_id,
            "state": session.state_name,
            "extra": {
                "name": extra_name,
                "kind": kind,
                "frame": extra_frame,
                "rotation": extra_rot,
            }
        });
        if matches!(tool, PlacementTool::Shape(_)) {
            apply_default_shape_visuals(editor, &mut params["extra"]);
        }
        if matches!(tool, PlacementTool::TextBox)
            && frame.width().is_finite()
            && frame.height().is_finite()
            && frame.width() > 0.0
            && frame.height() > 0.0
        {
            params["measured_size"] = serde_json::json!({
                "w": frame.width(),
                "h": frame.height(),
            });
        }
        if let Some(res) = editor.run("object.state_add_extra", params)
            && let Some(id) = res.get("id").and_then(serde_json::Value::as_str)
            && let Some(active) = editor.ui.editing_state.as_mut()
        {
            let extra_id = id.to_owned();
            let slide_id = active.slide_id.clone();
            let object_id = active.object_id.clone();
            let state_name = active.state_name.clone();
            active.selected_extra = Some(extra_id.clone());
            if matches!(tool, PlacementTool::TextBox) {
                super::inline_edit::start_extra_inline_edit(
                    editor,
                    &slide_id,
                    &object_id,
                    &state_name,
                    &extra_id,
                );
            }
        }
        return;
    }
    let is_text = matches!(tool, PlacementTool::TextBox);
    let kind = if is_point_text {
        serde_json::json!({
            "type": "text",
            "text": "",
            "point_text": true,
            "style": {
                "color": editor.session.course.theme.text.0,
                "wrap": false,
            }
        })
    } else {
        placement_kind_and_size(editor, tool).0
    };
    let mut params = serde_json::json!({
        "slide": editor.selection.slide,
        "kind": kind,
        "frame": {
            "x": frame.min.x.round(),
            "y": frame.min.y.round(),
            "w": frame.width().round().max(1.0),
            "h": frame.height().round().max(1.0)
        }
    });
    if is_text
        && frame.width().is_finite()
        && frame.height().is_finite()
        && frame.width() > 0.0
        && frame.height() > 0.0
    {
        params["measured_size"] = serde_json::json!({
            "w": frame.width(),
            "h": frame.height(),
        });
    }
    match tool {
        PlacementTool::Button => {
            let states = coursecraft_course::default_button_states(
                &editor.session.course.theme,
                &editor.session.course.theme.accent,
            );
            params["states"] = serde_json::json!(states);
        }
        PlacementTool::Shape(kind) => {
            params["name"] = serde_json::json!(next_shape_name(editor, *kind));
            apply_default_shape_visuals(editor, &mut params);
        }
        PlacementTool::Spotlight(_) => {
            params["name"] =
                serde_json::json!(crate::toolbar::next_object_name(editor, "Spotlight"));
        }
        PlacementTool::Hotspot(_) => {
            params["name"] = serde_json::json!(crate::toolbar::next_object_name(editor, "Hotspot"));
        }
        _ => {}
    }
    if let Some(ref lid) = editor.selection.layer {
        params["layer"] = serde_json::json!(lid);
    }
    // Audio and video play when the slide reaches them, and a slide (or the
    // layer it is placed on) shorter than the media grows to fit it, in the
    // same undo step.
    let media = match tool {
        PlacementTool::Audio { src } => Some((coursecraft_playback::MediaKind::Audio, src)),
        PlacementTool::Video { src } => Some((coursecraft_playback::MediaKind::Video, src)),
        _ => None,
    };
    if let Some((kind, src)) = media {
        let on_layer = editor.selection.layer.is_some();
        let slide = editor.selection.slide.clone();
        let fit = editor.media_fit_step(&slide, editor.selection.layer.as_deref(), kind, src);
        let mut steps = vec![("object.add".to_owned(), params)];
        if let Some((step, _)) = &fit {
            steps.push(step.clone());
        }
        if editor.run_batch(&steps).is_some()
            && let Some((_, duration_ms)) = fit
        {
            editor.note_timeline_fitted(on_layer, kind, duration_ms);
        }
        return;
    }
    let result = editor.run("object.add", params);
    if let PlacementTool::Shape(kind) = tool
        && coursecraft_course::shape_allows_text(*kind)
        && let Some(id) = result
            .as_ref()
            .and_then(|value| value.get("id"))
            .and_then(serde_json::Value::as_str)
    {
        editor.ui.fresh_shape = Some((editor.selection.slide.clone(), id.to_owned()));
    }
    if is_text
        && let Some(id) = result
            .as_ref()
            .and_then(|value| value.get("id"))
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    {
        editor.ui.fresh_placeholder = Some((
            editor.selection.slide.clone(),
            id.clone(),
            editor.session.undo_position(),
        ));
        editor.ui.fresh_placeholder_touched = false;
        start_inline_edit(editor, &id);
    }
}

/// Snap a placement frame's moving edges, keeping the anchored corner still.
///
/// Snapping is skipped when it would shrink the frame below the minimum, and
/// only guides for edges the drag actually moves are kept.
fn snap_placement_frame(
    editor: &Editor,
    raw: Rect,
    t: &SlideTransform,
    moves_left: bool,
    moves_right: bool,
    moves_top: bool,
    moves_bottom: bool,
) -> (Rect, Vec<crate::snap::SnapGuide>) {
    let scale = t.scale();
    if !editor.ui.snap_to_guides || !scale.is_finite() || scale <= 0.0 {
        return (raw, Vec::new());
    }
    let slide = slide_space_rect(editor);
    let targets = snap_targets(editor, &[]);
    let result = crate::snap::snap_rect(raw, &targets, slide, 6.0 / scale);

    let mut frame = raw;
    let mut guides = Vec::new();
    let x_guide = if moves_left || moves_right {
        result.guides.iter().find(|guide| guide.vertical)
    } else {
        None
    };
    if let Some(guide) = x_guide {
        let mut candidate = frame;
        if moves_right {
            candidate.max.x += result.offset.x;
        } else {
            candidate.min.x += result.offset.x;
        }
        let edge = if moves_right {
            candidate.max.x
        } else {
            candidate.min.x
        };
        if (edge - guide.at).abs() <= 0.01
            && candidate.width() >= PLACEMENT_MIN_SIZE.min(slide.width())
            && candidate.min.x >= slide.min.x - 0.01
            && candidate.max.x <= slide.max.x + 0.01
        {
            frame = candidate;
            guides.push(*guide);
        }
    }
    let y_guide = if moves_top || moves_bottom {
        result.guides.iter().find(|guide| !guide.vertical)
    } else {
        None
    };
    if let Some(guide) = y_guide {
        let mut candidate = frame;
        if moves_bottom {
            candidate.max.y += result.offset.y;
        } else {
            candidate.min.y += result.offset.y;
        }
        let edge = if moves_bottom {
            candidate.max.y
        } else {
            candidate.min.y
        };
        if (edge - guide.at).abs() <= 0.01
            && candidate.height() >= PLACEMENT_MIN_SIZE.min(slide.height())
            && candidate.min.y >= slide.min.y - 0.01
            && candidate.max.y <= slide.max.y + 0.01
        {
            frame = candidate;
            guides.push(*guide);
        }
    }
    (frame, guides)
}

/// Follow an armed placement press until release, then place the object.
pub(super) fn process_placement_drag(editor: &mut Editor, t: &SlideTransform, ui: &Ui) {
    let Some(drag) = editor.ui.placement_drag.clone() else {
        return;
    };
    let Some(tool) = editor.ui.placement_tool.clone() else {
        editor.ui.placement_drag = None;
        return;
    };
    ui.ctx().request_repaint();

    let pointer = ui
        .input(|i| i.pointer.interact_pos())
        .unwrap_or_else(|| t.to_screen_pos(drag.start_slide));
    let (primary_down, primary_released, shift, command_held) = ui.input(|i| {
        (
            i.pointer.primary_down(),
            i.pointer.primary_released(),
            i.modifiers.shift,
            i.modifiers.command,
        )
    });

    let start_screen = t.to_screen_pos(drag.start_slide);
    let moved = (pointer - start_screen).length();
    let is_click = !moved.is_finite() || moved < PLACEMENT_CLICK_SLOP;
    let slide = slide_space_rect(editor);
    let allow_work_area = editor.ui.prefs.show_off_slide_objects;
    if !allow_work_area && !slide.contains(drag.start_slide) {
        // A press outside the slide never places anything. A drag leaves the
        // tool armed; a plain click outside still cancels it as before.
        if primary_released || !primary_down {
            editor.ui.placement_drag = None;
            editor.ui.snap_guides.clear();
            if is_click {
                editor.ui.placement_tool = None;
            }
        }
        return;
    }
    let end_slide = t.to_slide_pos(pointer);
    let ratio = placement_aspect(&tool, shift);
    let bounds = if allow_work_area {
        let limit = coursecraft_course::MAX_OBJECT_FRAME_SIZE;
        Rect::from_min_max(pos2(-limit, -limit), pos2(limit, limit))
    } else {
        slide
    };
    let computed =
        placement_frame_from_drag(drag.start_slide, end_slide, bounds, ratio).map(|frame| {
            Rect::from_min_size(
                frame.min,
                frame
                    .size()
                    .min(egui::Vec2::splat(coursecraft_course::MAX_OBJECT_FRAME_SIZE)),
            )
        });

    let placed_frame = if is_click {
        None
    } else if let Some(raw) = computed {
        if editor.ui.snap_to_guides && !command_held {
            Some(snap_placement_frame(
                editor,
                raw,
                t,
                end_slide.x < drag.start_slide.x,
                end_slide.x >= drag.start_slide.x,
                end_slide.y < drag.start_slide.y,
                end_slide.y >= drag.start_slide.y,
            ))
        } else {
            Some((raw, Vec::new()))
        }
    } else {
        None
    };

    if primary_released || !primary_down {
        editor.ui.placement_drag = None;
        editor.ui.snap_guides.clear();
        editor.ui.placement_tool = None;
        if is_click {
            let frame = if matches!(tool, PlacementTool::TextBox) {
                point_text_click_frame(editor, ui.ctx(), drag.start_slide)
            } else {
                let (_, (w, h)) = placement_kind_and_size(editor, &tool);
                default_placement_frame(editor, drag.start_slide, w, h)
            };
            place_object(editor, &tool, frame, true);
        } else if let Some((frame, _)) = placed_frame {
            place_object(editor, &tool, frame, false);
        }
        return;
    }

    if is_click {
        editor.ui.snap_guides.clear();
        if let Some(state) = editor.ui.placement_drag.as_mut() {
            state.frame = Rect::from_min_size(drag.start_slide, vec2(0.0, 0.0));
        }
        return;
    }

    if let Some((frame, guides)) = placed_frame {
        editor.ui.snap_guides = guides;
        if let Some(state) = editor.ui.placement_drag.as_mut() {
            state.frame = frame;
        }
    } else {
        editor.ui.snap_guides.clear();
    }
}

#[allow(clippy::cognitive_complexity)]
pub(super) fn start_drag_if_pressed(
    editor: &mut Editor,
    start_pos: Pos2,
    t: &SlideTransform,
    items: &[DrawItem],
    modifiers: egui::Modifiers,
    ppp: f32,
) {
    editor.ui.last_active_area = crate::ActiveArea::Canvas;
    if let Some(session) = editor.editing_custom_state().cloned() {
        if is_locked(editor, &session.object_id) {
            return;
        }
        if let Some((extra_id, world_rect, world_rot)) = selected_state_extra_geometry(editor) {
            let screen_rect = t.to_screen_rect(world_rect);
            let rot_handle = rotate_handle_center(screen_rect, world_rot);
            if Rect::from_center_size(rot_handle, vec2(14.0, 14.0)).contains(start_pos) {
                let centre = screen_rect.center();
                let start_angle = (start_pos.y - centre.y).atan2(start_pos.x - centre.x);
                editor.ui.canvas_drag = Some(CanvasDrag {
                    op: DragOp::StateExtraRotate {
                        centre,
                        start_angle,
                        orig_rotation: world_rot,
                    },
                    object_id: extra_id,
                    orig_frame: world_rect,
                    start_screen: start_pos,
                    frames: Vec::new(),
                    alt_duplicate: false,
                });
                return;
            }
            for (h, c) in rotated_handle_centers(screen_rect, world_rot) {
                if Rect::from_center_size(c, vec2(HANDLE_HIT_PX, HANDLE_HIT_PX)).contains(start_pos)
                {
                    editor.ui.canvas_drag = Some(CanvasDrag {
                        op: DragOp::StateExtraResize {
                            handle: h,
                            rotation: world_rot,
                        },
                        object_id: extra_id,
                        orig_frame: world_rect,
                        start_screen: start_pos,
                        frames: Vec::new(),
                        alt_duplicate: false,
                    });
                    return;
                }
            }
        }
        if editor.ui.prefs.show_off_slide_objects || t.slide_rect().contains(start_pos) {
            let slide_pos = t.to_slide_pos(start_pos);
            if let Some((extra_id, world_rect, _)) = pick_state_extra(editor, slide_pos) {
                if let Some(active) = editor.ui.editing_state.as_mut() {
                    active.selected_extra = Some(extra_id.clone());
                }
                editor.ui.canvas_drag = Some(CanvasDrag {
                    op: DragOp::StateExtraMove,
                    object_id: extra_id.clone(),
                    orig_frame: world_rect,
                    start_screen: start_pos,
                    frames: vec![(extra_id, world_rect)],
                    alt_duplicate: false,
                });
                return;
            }
        }
        if session.selected_extra.is_none()
            && !is_linked_spotlight(editor, &session.object_id)
            && let Some(item) = items.iter().find(|item| {
                !item.is_state_extra && item.hit == Hit::Object(session.object_id.clone())
            })
        {
            let screen_rect = t.to_screen_rect(item.rect);
            let handle = rotate_handle_center(screen_rect, item.rotation);
            if Rect::from_center_size(handle, vec2(14.0, 14.0)).contains(start_pos) {
                let centre = screen_rect.center();
                let start_angle = (start_pos.y - centre.y).atan2(start_pos.x - centre.x);
                editor.ui.canvas_drag = Some(CanvasDrag {
                    op: DragOp::Rotate {
                        centre,
                        start_angle,
                        orig_rotation: item.rotation,
                    },
                    object_id: session.object_id.clone(),
                    orig_frame: item.rect,
                    start_screen: start_pos,
                    frames: Vec::new(),
                    alt_duplicate: false,
                });
                return;
            }
            let unscaled_state_frame = custom_state_frame_and_scale(editor, &session)
                .map_or(item.rect, |(frame, _)| frame);
            for (h, c) in rotated_handle_centers(screen_rect, item.rotation) {
                if handle_on_line(h, unscaled_state_frame) {
                    continue;
                }
                if Rect::from_center_size(c, vec2(HANDLE_HIT_PX, HANDLE_HIT_PX)).contains(start_pos)
                {
                    editor.ui.canvas_drag = Some(CanvasDrag {
                        op: DragOp::Resize {
                            handle: h,
                            rotation: item.rotation,
                        },
                        object_id: session.object_id.clone(),
                        orig_frame: unscaled_state_frame,
                        start_screen: start_pos,
                        frames: vec![(session.object_id.clone(), unscaled_state_frame)],
                        alt_duplicate: false,
                    });
                    return;
                }
            }
            let slide_pos = t.to_slide_pos(start_pos);
            if finite_pos(slide_pos) && coursecraft_render::item_hit_test(item, slide_pos) {
                editor.ui.canvas_drag = Some(CanvasDrag {
                    op: DragOp::Move,
                    object_id: session.object_id.clone(),
                    orig_frame: unscaled_state_frame,
                    start_screen: start_pos,
                    frames: vec![(session.object_id.clone(), unscaled_state_frame)],
                    alt_duplicate: false,
                });
            }
        }
        return;
    }
    // A locked object has no canvas handles: pressing the canvas leaves it.
    if editor
        .selection
        .ids()
        .iter()
        .any(|id| is_locked(editor, id))
    {
        editor.selection.clear_objects();
    }
    let mut path_point_hit = None;
    if !editor.selection.is_multi()
        && let Some(ref sel_id) = editor.selection.object
        && let Some(slide) = editor.session.course.slide(&editor.selection.slide)
        && let Some((obj, _)) = slide.object(sel_id)
        && let ObjectKind::Path { path } = &obj.kind
    {
        let editing = editor
            .ui
            .path_edit
            .as_ref()
            .is_some_and(|edit| &edit.object == sel_id);
        let connector = path.connector.is_some();
        let last_index = path.points.len().saturating_sub(1);
        if editing || path.points.len() == 2 || connector {
            for (index, point) in path.points.iter().enumerate() {
                if !editing && connector && index != 0 && index != last_index {
                    continue;
                }
                let point_slide = pos2(
                    obj.frame.x + point.x * obj.frame.w,
                    obj.frame.y + point.y * obj.frame.h,
                );
                let centre = t.to_screen_pos(point_slide);
                let hit_rect = Rect::from_center_size(centre, vec2(12.0, 12.0));
                if hit_rect.contains(start_pos) {
                    if editing && let Some(edit) = editor.ui.path_edit.as_mut() {
                        edit.selected_point = Some(index);
                    }
                    let start_slide = t.to_slide_pos(start_pos);
                    let press_offset = if finite_pos(start_slide) {
                        point_slide - start_slide
                    } else {
                        egui::Vec2::ZERO
                    };
                    path_point_hit = Some((
                        sel_id.clone(),
                        index,
                        path.points.clone(),
                        path.points.len() == 2,
                        Rect::from_min_size(
                            pos2(obj.frame.x, obj.frame.y),
                            vec2(obj.frame.w, obj.frame.h),
                        ),
                        press_offset,
                    ));
                    break;
                }
            }
        }
    }
    if let Some((id, index, original, two_point, orig_frame, press_offset)) = path_point_hit {
        editor.ui.canvas_drag = Some(CanvasDrag {
            op: DragOp::PathPoint {
                index,
                original,
                two_point,
                press_offset,
            },
            object_id: id,
            orig_frame,
            start_screen: start_pos,
            frames: Vec::new(),
            alt_duplicate: false,
        });
        return;
    }
    let mut path_handle_hit = None;
    if !editor.selection.is_multi()
        && let Some(ref sel_id) = editor.selection.object
        && let Some(slide) = editor.session.course.slide(&editor.selection.slide)
        && let Some((obj, _)) = slide.object(sel_id)
    {
        for (path_idx, path) in obj.motion_paths.iter().enumerate() {
            // Where the path is drawn: from where the timeline paths before it leave the object.
            let from =
                coursecraft_logic::timeline_path_from(&obj.motion_paths, path_idx, obj.frame)
                    .offset;
            let origin = pos2(obj.frame.x + from.0, obj.frame.y + from.1);
            for (idx, pt) in path.points.iter().enumerate() {
                if path.relative && idx == 0 {
                    continue;
                }
                let slide_pt = if path.relative {
                    pos2(origin.x + pt.x, origin.y + pt.y)
                } else {
                    pos2(pt.x, pt.y)
                };
                let screen_pt = t.to_screen_pos(slide_pt);
                let h_rect = Rect::from_center_size(screen_pt, vec2(10.0, 10.0));
                if h_rect.contains(start_pos) {
                    let start_slide = t.to_slide_pos(start_pos);
                    let press_offset = if finite_pos(start_slide) {
                        slide_pt - start_slide
                    } else {
                        egui::Vec2::ZERO
                    };
                    path_handle_hit = Some((
                        sel_id.clone(),
                        path.id.clone(),
                        idx,
                        path.points.clone(),
                        path.relative,
                        origin,
                        press_offset,
                    ));
                    break;
                }
            }
            if path_handle_hit.is_some() {
                break;
            }
        }
    }

    if path_handle_hit.is_none()
        && let Some((object_id, column, before, original)) = table_border_hit(editor, t, start_pos)
    {
        let frame = editor
            .session
            .course
            .slide(&editor.selection.slide)
            .and_then(|slide| slide.object(&object_id))
            .map(|(object, _)| {
                Rect::from_min_size(
                    pos2(object.frame.x, object.frame.y),
                    vec2(object.frame.w, object.frame.h),
                )
            })
            .unwrap_or(Rect::ZERO);
        editor.ui.canvas_drag = Some(CanvasDrag {
            op: DragOp::TableBorder {
                column,
                before,
                original,
            },
            object_id,
            orig_frame: frame,
            start_screen: start_pos,
            frames: Vec::new(),
            alt_duplicate: false,
        });
        return;
    }

    let mut adjust_handle_hit = None;
    if path_handle_hit.is_none()
        && editor.ui.preview_state.is_none()
        && !editor.selection.is_multi()
        && let Some(ref sel_id) = editor.selection.object
        && let Some(slide) = editor.session.course.slide(&editor.selection.slide)
        && let Some((obj, _)) = slide.object(sel_id)
        && let coursecraft_course::ObjectKind::Shape { shape, adjust, .. } = &obj.kind
        && coursecraft_course::shape_is_adjustable(*shape)
    {
        let hits = coursecraft_render::adjust_handles(*shape, obj.frame.w, obj.frame.h, adjust);
        for (index, (x, y)) in hits.iter().enumerate() {
            let handle_slide = pos2(obj.frame.x + x, obj.frame.y + y);
            let screen = t.to_screen_pos(handle_slide);
            let hit_rect = Rect::from_center_size(screen, vec2(12.0, 12.0));
            if hit_rect.contains(start_pos) {
                let start_slide = t.to_slide_pos(start_pos);
                let press_offset = if finite_pos(start_slide) {
                    handle_slide - start_slide
                } else {
                    egui::Vec2::ZERO
                };
                adjust_handle_hit = Some((sel_id.clone(), index, adjust.clone(), press_offset));
                break;
            }
        }
    }

    let frames = selection_frames(editor);
    let bbox = frames.iter().fold(None, |acc: Option<Rect>, (id, _)| {
        let Some(item) = items
            .iter()
            .find(|item| item.hit == Hit::Object(id.clone()))
        else {
            return acc;
        };
        let bounds = coursecraft_render::item_bounds(item);
        Some(acc.map_or(bounds, |current| current.union(bounds)))
    });
    let bbox = bbox.or_else(|| frames_bbox(&frames));
    // A selected master placeholder has no item (it composes to nothing):
    // synthesize its geometry so rotate/resize handles use its own
    // rotation instead of the axis-aligned selection box.
    let mut placeholder_item: Option<DrawItem> = None;
    let primary_item = if editor.selection.is_multi() {
        None
    } else {
        editor.selection.object.as_ref().and_then(|id| {
            match items
                .iter()
                .find(|item| item.hit == Hit::Object(id.clone()))
            {
                Some(item) => Some(item),
                None => {
                    placeholder_item = editor
                        .session
                        .course
                        .slide(&editor.selection.slide)
                        .and_then(|slide| slide.object(id))
                        .and_then(|(object, _)| super::hit_test::placeholder_item(object));
                    placeholder_item.as_ref()
                }
            }
        })
    };
    let mut handle_hit = None;
    let mut rotate_hit = None;

    if path_handle_hit.is_none()
        && adjust_handle_hit.is_none()
        && let Some(item) = primary_item
    {
        let screen_rect = t.to_screen_rect(item.rect);
        let handle = rotate_handle_center(screen_rect, item.rotation);
        if Rect::from_center_size(handle, vec2(14.0, 14.0)).contains(start_pos) {
            let centre = screen_rect.center();
            let start_angle = (start_pos.y - centre.y).atan2(start_pos.x - centre.x);
            rotate_hit = Some((centre, start_angle, item.rotation));
        }
    }

    // A linked spotlight's frame follows its targets: no resize handles while one is selected.
    let linked_spotlight = editor
        .selection
        .ids()
        .iter()
        .any(|id| is_linked_spotlight(editor, id));
    if path_handle_hit.is_none()
        && adjust_handle_hit.is_none()
        && rotate_hit.is_none()
        && !linked_spotlight
        && let Some(bbox) = bbox
    {
        let (centers, orig) = match primary_item {
            Some(item) => {
                let screen_rect = t.to_screen_rect(item.rect);
                (
                    rotated_handle_centers(screen_rect, item.rotation),
                    item.rect,
                )
            }
            None => (get_handle_centers(t.to_screen_rect(bbox)), bbox),
        };
        for (h, c) in centers {
            if handle_on_line(h, orig) {
                continue;
            }
            let h_rect = Rect::from_center_size(c, vec2(HANDLE_HIT_PX, HANDLE_HIT_PX));
            if h_rect.contains(start_pos) {
                handle_hit = Some((h, orig));
                break;
            }
        }
    }

    // The frame's own handles win over a bend handle under them.
    if path_handle_hit.is_none()
        && adjust_handle_hit.is_none()
        && rotate_hit.is_none()
        && handle_hit.is_none()
        && super::motion_handles::start_bend(editor, t, start_pos)
    {
        return;
    }

    let mut region_handle_hit = None;
    let mut region_hit = None;

    if path_handle_hit.is_none()
        && handle_hit.is_none()
        && let Some(slide) = editor.session.course.slide(&editor.selection.slide)
        && let Some(ref q) = slide.question
        && q.kind == QuestionKind::Hotspot
    {
        if let Some(ref sel_r_id) = editor.ui.question.selected_region
            && let Some(region) = q.regions.iter().find(|r| &r.id == sel_r_id)
        {
            let r_rect = Rect::from_min_size(pos2(region.x, region.y), vec2(region.w, region.h));
            let screen_rect = t.to_screen_rect(r_rect);
            for (h, c) in get_handle_centers(screen_rect) {
                let h_rect = Rect::from_center_size(c, vec2(HANDLE_HIT_PX, HANDLE_HIT_PX));
                if h_rect.contains(start_pos) {
                    region_handle_hit = Some((h, sel_r_id.clone(), r_rect));
                    break;
                }
            }
        }
        if region_handle_hit.is_none()
            && (editor.ui.prefs.show_off_slide_objects || t.slide_rect().contains(start_pos))
        {
            let slide_pos = t.to_slide_pos(start_pos);
            for region in q.regions.iter().rev() {
                let r_rect =
                    Rect::from_min_size(pos2(region.x, region.y), vec2(region.w, region.h));
                if r_rect.contains(slide_pos) {
                    region_hit = Some((region.id.clone(), r_rect));
                    break;
                }
            }
        }
    }

    let (item_handle_hit, item_hit) = if path_handle_hit.is_none()
        && handle_hit.is_none()
        && region_handle_hit.is_none()
        && region_hit.is_none()
    {
        super::question_items::press_targets(editor, items, t, start_pos)
    } else {
        (None, None)
    };

    if path_handle_hit.is_none()
        && adjust_handle_hit.is_none()
        && rotate_hit.is_none()
        && handle_hit.is_none()
        && !modifiers.alt
        && !modifiers.command
        && let Some((object_id, pressed)) = super::hit_test::table_cell_press(editor, t, start_pos)
    {
        // Shift keeps the anchor, so Shift+drag extends the current range.
        let anchor = match editor.ui.table_cell {
            Some(cell) if modifiers.shift => cell,
            _ => pressed,
        };
        editor.ui.canvas_drag = Some(CanvasDrag {
            op: DragOp::TableCells { anchor, pressed },
            object_id,
            orig_frame: Rect::ZERO,
            start_screen: start_pos,
            frames: Vec::new(),
            alt_duplicate: false,
        });
        return;
    }

    if let Some((sel_id, path_id, point_index, orig_points, relative, obj_origin, press_offset)) =
        path_handle_hit
    {
        editor.ui.canvas_drag = Some(CanvasDrag {
            op: DragOp::MotionPathPoint {
                path_id,
                point_index,
                orig_points,
                relative,
                obj_origin,
                press_offset,
            },
            object_id: sel_id,
            orig_frame: Rect::ZERO,
            start_screen: start_pos,
            frames: Vec::new(),
            alt_duplicate: false,
        });
    } else if let Some((sel_id, index, original, press_offset)) = adjust_handle_hit {
        let orig_frame = editor
            .session
            .course
            .slide(&editor.selection.slide)
            .and_then(|slide| slide.object(&sel_id))
            .map(|(obj, _)| {
                Rect::from_min_size(
                    pos2(obj.frame.x, obj.frame.y),
                    vec2(obj.frame.w, obj.frame.h),
                )
            })
            .unwrap_or(Rect::ZERO);
        editor.ui.canvas_drag = Some(CanvasDrag {
            op: DragOp::Adjust {
                index,
                original,
                press_offset,
            },
            object_id: sel_id,
            orig_frame,
            start_screen: start_pos,
            frames: Vec::new(),
            alt_duplicate: false,
        });
    } else if let Some((centre, start_angle, orig_rotation)) = rotate_hit {
        let primary = editor.selection.object.clone().unwrap_or_default();
        editor.ui.canvas_drag = Some(CanvasDrag {
            op: DragOp::Rotate {
                centre,
                start_angle,
                orig_rotation,
            },
            object_id: primary,
            orig_frame: primary_item.map_or(Rect::ZERO, |item| item.rect),
            start_screen: start_pos,
            frames: Vec::new(),
            alt_duplicate: false,
        });
    } else if let Some((h, orig_frame)) = handle_hit {
        let primary = editor
            .selection
            .object
            .clone()
            .or_else(|| frames.first().map(|(id, _)| id.clone()))
            .unwrap_or_default();
        let rotation = primary_item.map_or(0.0, |item| item.rotation);
        editor.ui.canvas_drag = Some(CanvasDrag {
            op: DragOp::Resize {
                handle: h,
                rotation,
            },
            object_id: primary,
            orig_frame,
            start_screen: start_pos,
            frames,
            alt_duplicate: false,
        });
    } else if let Some((h, region_id, orig_frame)) = region_handle_hit {
        editor.ui.canvas_drag = Some(CanvasDrag {
            op: DragOp::RegionResize(h),
            object_id: region_id,
            orig_frame,
            start_screen: start_pos,
            frames: Vec::new(),
            alt_duplicate: false,
        });
    } else if let Some((region_id, orig_frame)) = region_hit {
        editor.ui.question.selected_region = Some(region_id.clone());
        editor.ui.question.selected_item = Some(super::question_items::region_key(&region_id));
        editor.selection.clear_objects();
        editor.ui.canvas_drag = Some(CanvasDrag {
            op: DragOp::RegionMove,
            object_id: region_id,
            orig_frame,
            start_screen: start_pos,
            frames: Vec::new(),
            alt_duplicate: false,
        });
    } else if let Some((h, key, orig_frame)) = item_handle_hit {
        super::question_items::begin_drag(
            editor,
            DragOp::RegionResize(h),
            key,
            orig_frame,
            start_pos,
        );
    } else if let Some((key, orig_frame)) = item_hit {
        super::question_items::begin_drag(editor, DragOp::RegionMove, key, orig_frame, start_pos);
    } else if editor.ui.prefs.show_off_slide_objects || t.slide_rect().contains(start_pos) {
        let slide_pos = t.to_slide_pos(start_pos);
        if let Some((id, orig_frame)) = pick_object(
            &editor.session.course,
            &editor.selection,
            slide_pos,
            items,
            t.scale(),
            ppp,
        ) {
            let additive = modifiers.shift || modifiers.command;
            if additive && !editor.selection.contains(&id) {
                // Add on release (a click), so the press does not replace the selection.
                return;
            }
            // A modifier press on a selected object starts a move of the selection.
            // A click without a drag toggles it on release instead.
            if !editor.selection.contains(&id) {
                editor.select_object_group(&id);
            }
            // Moving a glued connector would immediately be undone by the
            // engine's re-route, so the press only selects it.
            let glued_connector = editor
                .session
                .course
                .slide(&editor.selection.slide)
                .and_then(|slide| slide.object(&id))
                .is_some_and(|(object, _)| {
                    matches!(&object.kind, ObjectKind::Path { path }
                        if path.connector.is_some()
                            && (path.start_glue.is_some() || path.end_glue.is_some()))
                });
            // A linked spotlight follows its targets, so the press only selects it too.
            if glued_connector || is_linked_spotlight(editor, &id) {
                return;
            }
            let frames = selection_frames(editor);
            editor.ui.canvas_drag = Some(CanvasDrag {
                op: DragOp::Move,
                object_id: id,
                orig_frame,
                start_screen: start_pos,
                frames,
                alt_duplicate: modifiers.alt,
            });
        } else {
            editor.ui.canvas_drag = Some(CanvasDrag {
                op: DragOp::Marquee,
                object_id: String::new(),
                orig_frame: Rect::ZERO,
                start_screen: start_pos,
                frames: Vec::new(),
                alt_duplicate: false,
            });
        }
    } else {
        // Dragging the canvas backdrop also draws a marquee.
        editor.ui.canvas_drag = Some(CanvasDrag {
            op: DragOp::Marquee,
            object_id: String::new(),
            orig_frame: Rect::ZERO,
            start_screen: start_pos,
            frames: Vec::new(),
            alt_duplicate: false,
        });
    }
}

pub(crate) fn apply_rotate_preview(items: &mut [DrawItem], object_id: &str, rotation: f32) {
    for item in items.iter_mut() {
        if item.hit == Hit::Object(object_id.to_owned()) && !item.is_state_extra {
            item.rotation = rotation;
        }
    }
}

/// The cursor shown while a canvas drag is active, or `None` to keep the default
/// (a marquee selection). Resize handles reuse the hover cursor of the handle.
pub(crate) fn active_drag_cursor(op: &DragOp, alt_duplicate: bool) -> Option<CursorIcon> {
    Some(match op {
        DragOp::Move if alt_duplicate => CursorIcon::Copy,
        DragOp::Move
        | DragOp::StateExtraMove
        | DragOp::RegionMove
        | DragOp::Rotate { .. }
        | DragOp::StateExtraRotate { .. }
        | DragOp::MotionPathPoint { .. }
        | DragOp::MotionPathBend { .. }
        | DragOp::Adjust { .. }
        | DragOp::PathPoint { .. } => CursorIcon::Grabbing,
        DragOp::Resize { handle, rotation } | DragOp::StateExtraResize { handle, rotation } => {
            handle_cursor(*handle, *rotation)
        }
        DragOp::RegionResize(handle) => handle_cursor(*handle, 0.0),
        DragOp::TableBorder { column: true, .. } => CursorIcon::ResizeColumn,
        DragOp::TableBorder { column: false, .. } => CursorIcon::ResizeRow,
        DragOp::TableCells { .. } => CursorIcon::Cell,
        DragOp::Marquee => return None,
    })
}

/// Every frame of a drag shows its cursor, even once the pointer leaves the
/// handle that started it.
fn show_active_drag_cursor(ui: &Ui, drag: &super::CanvasDrag, primary_down: bool) {
    if primary_down && let Some(cursor) = active_drag_cursor(&drag.op, drag.alt_duplicate) {
        ui.ctx().set_cursor_icon(cursor);
    }
}

#[allow(clippy::cognitive_complexity)]
pub(super) fn process_active_drag(
    editor: &mut Editor,
    items: &mut [DrawItem],
    t: &SlideTransform,
    ui: &Ui,
) {
    let Some(drag) = editor.ui.canvas_drag.clone() else {
        return;
    };
    ui.ctx().request_repaint();

    let current_pointer = ui.input(|i| i.pointer.interact_pos());
    let shift_held = ui.input(|i| i.modifiers.shift);
    let alt_held = ui.input(|i| i.modifiers.alt);
    let primary_down = ui.input(|i| i.pointer.primary_down());
    let primary_released = ui.input(|i| i.pointer.primary_released());

    let curr_screen = current_pointer.unwrap_or(drag.start_screen);
    let is_move = (curr_screen - drag.start_screen).length() >= 3.0;

    show_active_drag_cursor(ui, &drag, primary_down);

    if let DragOp::PathPoint {
        index,
        ref original,
        two_point,
        press_offset,
    } = drag.op
    {
        if primary_released || !primary_down {
            editor.ui.canvas_drag = None;
            if !is_move {
                return;
            }
        } else if !is_move {
            return;
        }
        let frame = drag.orig_frame;
        if !finite_rect(frame) || frame.width() <= 0.0 || frame.height() <= 0.0 {
            editor.ui.canvas_drag = None;
            return;
        }
        let connector_glues = editor
            .session
            .course
            .slide(&editor.selection.slide)
            .and_then(|slide| slide.object(&drag.object_id))
            .and_then(|(object, _)| match &object.kind {
                ObjectKind::Path { path } if path.connector.is_some() && path.points.len() == 2 => {
                    Some((path.start_glue.clone(), path.end_glue.clone()))
                }
                _ => None,
            });
        if let Some(slide_pos) = current_pointer.map(|pos| t.to_slide_pos(pos) + press_offset)
            && finite_pos(slide_pos)
        {
            let mut target = slide_pos;
            if two_point && shift_held {
                let other_index = if index == 0 { 1 } else { 0 };
                if let Some(other) = original.get(other_index) {
                    let other = pos2(
                        frame.min.x + other.x * frame.width(),
                        frame.min.y + other.y * frame.height(),
                    );
                    target = snap_45(other, target);
                }
            }
            let mut dragged_glue = None;
            if connector_glues.is_some()
                && let Some(snap) = current_pointer.and_then(|pointer| {
                    connector_snap(editor, t, pointer, Some(drag.object_id.as_str()), alt_held)
                })
            {
                target = snap.point;
                dragged_glue = Some(snap.glue);
            }
            if primary_released || !primary_down {
                editor.ui.canvas_drag = None;
                let points: Vec<Point> = original
                    .iter()
                    .enumerate()
                    .map(|(point_index, point)| {
                        if point_index == index {
                            Point {
                                x: target.x,
                                y: target.y,
                            }
                        } else {
                            Point {
                                x: frame.min.x + point.x * frame.width(),
                                y: frame.min.y + point.y * frame.height(),
                            }
                        }
                    })
                    .collect();
                if points
                    .iter()
                    .all(|point| point.x.is_finite() && point.y.is_finite())
                {
                    let params = if let Some((start_glue, end_glue)) = connector_glues {
                        let (start_glue, end_glue) = if index == 0 {
                            (dragged_glue, end_glue)
                        } else if index + 1 == original.len() {
                            (start_glue, dragged_glue)
                        } else {
                            (start_glue, end_glue)
                        };
                        serde_json::json!({
                            "slide": editor.selection.slide,
                            "object": drag.object_id,
                            "points": points,
                            "start_glue": start_glue,
                            "end_glue": end_glue,
                        })
                    } else {
                        serde_json::json!({
                            "slide": editor.selection.slide,
                            "object": drag.object_id,
                            "points": points,
                        })
                    };
                    editor.run("object.set_path", params);
                }
            } else {
                let normalized = coursecraft_course::PathPoint {
                    x: (target.x - frame.min.x) / frame.width(),
                    y: (target.y - frame.min.y) / frame.height(),
                };
                for item in items.iter_mut() {
                    if item.hit == Hit::Object(drag.object_id.clone())
                        && let Visual::Path(path) = &mut item.visual
                        && let Some(slot) = path.points.get_mut(index)
                    {
                        *slot = normalized;
                    }
                }
            }
        }
        return;
    }

    if let DragOp::Adjust {
        index,
        ref original,
        press_offset,
    } = drag.op
    {
        if primary_released || !primary_down {
            editor.ui.canvas_drag = None;
            if !is_move {
                return;
            }
        } else if !is_move {
            return;
        }
        let shape = editor
            .session
            .course
            .slide(&editor.selection.slide)
            .and_then(|slide| slide.object(&drag.object_id))
            .and_then(|(obj, _)| match &obj.kind {
                coursecraft_course::ObjectKind::Shape { shape, .. } => {
                    Some((*shape, obj.frame.w, obj.frame.h))
                }
                _ => None,
            });
        let Some((kind, w, h)) = shape else {
            editor.ui.canvas_drag = None;
            return;
        };
        let slide_point = t.to_slide_pos(curr_screen) + press_offset;
        let point = (
            slide_point.x - drag.orig_frame.min.x,
            slide_point.y - drag.orig_frame.min.y,
        );
        let preview = coursecraft_render::adjust_from_point(kind, w, h, original, index, point);

        if primary_released || !primary_down {
            editor.ui.canvas_drag = None;
            if preview != *original {
                let kind_json = editor
                    .session
                    .course
                    .slide(&editor.selection.slide)
                    .and_then(|slide| slide.object(&drag.object_id))
                    .and_then(|(obj, _)| serde_json::to_value(&obj.kind).ok())
                    .map(|mut kind| {
                        kind["adjust"] = serde_json::json!(preview);
                        kind
                    });
                if let Some(kind) = kind_json {
                    editor.run(
                        "object.update",
                        serde_json::json!({
                            "slide": editor.selection.slide,
                            "object": drag.object_id,
                            "kind": kind,
                        }),
                    );
                }
            }
        } else {
            for item in items.iter_mut() {
                if item.hit == Hit::Object(drag.object_id.clone())
                    && let Visual::Shape { adjust, .. } = &mut item.visual
                {
                    *adjust = preview.clone();
                }
            }
        }
        return;
    }

    if let DragOp::MotionPathPoint {
        ref path_id,
        point_index,
        ref orig_points,
        relative,
        obj_origin,
        press_offset,
    } = drag.op
    {
        if primary_released || !primary_down {
            editor.ui.canvas_drag = None;
            if is_move {
                let current_slide_pos = t.to_slide_pos(curr_screen) + press_offset;
                let mut new_points = orig_points.clone();
                let new_pt = if relative {
                    coursecraft_course::Point {
                        x: (current_slide_pos.x - obj_origin.x).round(),
                        y: (current_slide_pos.y - obj_origin.y).round(),
                    }
                } else {
                    coursecraft_course::Point {
                        x: current_slide_pos.x.round(),
                        y: current_slide_pos.y.round(),
                    }
                };
                if point_index < new_points.len() {
                    new_points[point_index] = new_pt;
                    editor.run(
                        "object.update_motion_path",
                        serde_json::json!({
                            "slide": editor.selection.slide,
                            "object": drag.object_id,
                            "path": path_id,
                            "points": new_points,
                        }),
                    );
                }
            }
        }
        return;
    }

    if matches!(drag.op, DragOp::MotionPathBend { .. }) {
        if primary_released || !primary_down {
            editor.ui.canvas_drag = None;
            super::motion_handles::finish_bend(editor, &drag, t, curr_screen);
        }
        return;
    }

    if let DragOp::StateExtraRotate {
        centre,
        start_angle,
        orig_rotation,
    } = drag.op
    {
        let current_angle = (curr_screen.y - centre.y).atan2(curr_screen.x - centre.x);
        let mut degrees = orig_rotation + (current_angle - start_angle).to_degrees();
        if shift_held {
            degrees = (degrees / 15.0).round() * 15.0;
        }
        let rotation = coursecraft_course::normalize_rotation(degrees);
        if primary_released || !primary_down {
            editor.ui.canvas_drag = None;
            let orig = coursecraft_course::normalize_rotation(orig_rotation);
            if (rotation - orig).abs() > 0.001
                && let Some(session) = editor.editing_custom_state().cloned()
                && let Some(parent) = editor
                    .session
                    .course
                    .slide(&session.slide_id)
                    .and_then(|s| s.object(&session.object_id))
                    .map(|(o, _)| o.clone())
            {
                let extra_rot = world_to_extra_rotation(&parent, &session.state_name, rotation);
                editor.run(
                    "object.state_update_extra",
                    serde_json::json!({
                        "slide": session.slide_id,
                        "object": session.object_id,
                        "state": session.state_name,
                        "extra": drag.object_id,
                        "patch": {
                            "rotation": extra_rot,
                        }
                    }),
                );
            }
        }
        return;
    }

    if matches!(
        drag.op,
        DragOp::StateExtraMove | DragOp::StateExtraResize { .. }
    ) {
        let scale = t.scale();
        let preview_rect = if is_move {
            compute_drag_frame(&drag, curr_screen, shift_held, scale)
        } else {
            drag.orig_frame
        };
        if primary_released || !primary_down {
            editor.ui.canvas_drag = None;
            if is_move
                && let Some(session) = editor.editing_custom_state().cloned()
                && let Some(parent) = editor
                    .session
                    .course
                    .slide(&session.slide_id)
                    .and_then(|s| s.object(&session.object_id))
                    .map(|(o, _)| o.clone())
            {
                let new_frame = world_to_extra_frame(&parent, &session.state_name, preview_rect);
                let orig_frame =
                    world_to_extra_frame(&parent, &session.state_name, drag.orig_frame);
                if new_frame != orig_frame {
                    editor.run(
                        "object.state_update_extra",
                        serde_json::json!({
                            "slide": session.slide_id,
                            "object": session.object_id,
                            "state": session.state_name,
                            "extra": drag.object_id,
                            "patch": {
                                "frame": {
                                    "x": new_frame.x,
                                    "y": new_frame.y,
                                    "w": new_frame.w,
                                    "h": new_frame.h,
                                }
                            }
                        }),
                    );
                }
            }
        }
        return;
    }

    if let DragOp::Rotate {
        centre,
        start_angle,
        orig_rotation,
    } = drag.op
    {
        let current_angle = (curr_screen.y - centre.y).atan2(curr_screen.x - centre.x);
        let mut degrees = orig_rotation + (current_angle - start_angle).to_degrees();
        if shift_held {
            degrees = (degrees / 15.0).round() * 15.0;
        }
        let rotation = coursecraft_course::normalize_rotation(degrees);
        if primary_released || !primary_down {
            editor.ui.canvas_drag = None;
            let orig = coursecraft_course::normalize_rotation(orig_rotation);
            if (rotation - orig).abs() > 0.001 {
                if let Some(session) = editor.editing_custom_state().cloned()
                    && session.object_id == drag.object_id
                {
                    editor.run(
                        "object.patch_state",
                        serde_json::json!({
                            "slide": session.slide_id,
                            "object": session.object_id,
                            "name": session.state_name,
                            "patch": {
                                "rotation": rotation,
                            },
                        }),
                    );
                } else {
                    editor.run(
                        "object.set_rotation",
                        serde_json::json!({
                            "slide": editor.selection.slide,
                            "object": drag.object_id,
                            "degrees": rotation,
                        }),
                    );
                }
            }
        } else {
            apply_rotate_preview(items, &drag.object_id, rotation);
        }
        return;
    }

    if let DragOp::TableCells { anchor, pressed } = drag.op {
        if primary_released || !primary_down {
            editor.ui.canvas_drag = None;
        }
        let cell = editor
            .session
            .course
            .slide(&editor.selection.slide)
            .and_then(|slide| slide.object(&drag.object_id))
            .and_then(|(object, _)| {
                super::hit_test::table_cell_at_point(object, t.to_slide_pos(curr_screen))
            });
        if let Some(cell) = cell
            && (cell != pressed || editor.ui.table_cell_focus.is_some())
        {
            editor.ui.table_cell = Some(anchor);
            editor.ui.table_cell_focus = (cell != anchor).then_some(cell);
        }
        return;
    }

    if let DragOp::TableBorder {
        column,
        before,
        ref original,
    } = drag.op
    {
        let frame = drag.orig_frame;
        if !frame.is_positive() || before == 0 || before >= original.len() {
            editor.ui.canvas_drag = None;
            return;
        }
        let start = t.to_slide_pos(drag.start_screen);
        let current = t.to_slide_pos(curr_screen);
        if !start.x.is_finite()
            || !start.y.is_finite()
            || !current.x.is_finite()
            || !current.y.is_finite()
        {
            editor.ui.canvas_drag = None;
            return;
        }
        let moved = if column {
            (current.x - start.x) / frame.width()
        } else {
            (current.y - start.y) / frame.height()
        };
        let mut values = original.clone();
        let left_index = before.saturating_sub(1);
        let (Some(left), Some(right)) =
            (values.get(left_index).copied(), values.get(before).copied())
        else {
            editor.ui.canvas_drag = None;
            return;
        };
        let pair = left + right;
        if pair > coursecraft_course::TABLE_MIN_FRACTION * 2.0 && moved.is_finite() {
            let next_left = (left + moved).clamp(
                coursecraft_course::TABLE_MIN_FRACTION,
                pair - coursecraft_course::TABLE_MIN_FRACTION,
            );
            if let Some(slot) = values.get_mut(left_index) {
                *slot = next_left;
            }
            if let Some(slot) = values.get_mut(before) {
                *slot = pair - next_left;
            }
        }
        if primary_released || !primary_down {
            editor.ui.canvas_drag = None;
            let params = if column {
                serde_json::json!({
                    "slide": editor.selection.slide,
                    "object": drag.object_id,
                    "columns": values,
                })
            } else {
                serde_json::json!({
                    "slide": editor.selection.slide,
                    "object": drag.object_id,
                    "rows": values,
                })
            };
            editor.run("table.resize", params);
        } else {
            for item in items.iter_mut() {
                if item.hit != Hit::Object(drag.object_id.clone()) {
                    continue;
                }
                if let Visual::Table(table) = &mut item.visual {
                    if column {
                        table.columns = values.clone();
                    } else {
                        for (row, height) in table.rows.iter_mut().zip(values.iter().copied()) {
                            row.height = height;
                        }
                    }
                }
            }
        }
        return;
    }

    let delta = curr_screen - drag.start_screen;
    let is_move = delta.length() >= 3.0;

    if matches!(drag.op, DragOp::Marquee) {
        if primary_released || !primary_down {
            editor.ui.canvas_drag = None;
            if is_move {
                let marquee = Rect::from_two_pos(drag.start_screen, curr_screen);
                let slide_rect = screen_rect_to_slide(t, marquee);
                let mut ids = if shift_held {
                    editor.selection.ids()
                } else {
                    Vec::new()
                };
                let inside_only = marquee_inside_only(drag.start_screen, curr_screen);
                let taken = |bounds: Rect| {
                    if inside_only {
                        slide_rect.contains_rect(bounds)
                    } else {
                        bounds.intersects(slide_rect)
                    }
                };
                let slide = editor.session.course.slide(&editor.selection.slide);
                if let Some(slide) = slide {
                    let owned = match editor.selection.layer.as_deref() {
                        Some(lid) => slide.layer(lid).map_or(&[][..], |l| &l.objects),
                        None => &slide.objects,
                    };
                    let drawn: Vec<(&coursecraft_course::Object, Rect)> = items
                        .iter()
                        .filter_map(|item| {
                            let Hit::Object(ref id) = item.hit else {
                                return None;
                            };
                            let object = owned.iter().find(|o| &o.id == id)?;
                            Some((object, coursecraft_render::item_bounds(item)))
                        })
                        .collect();
                    // A group is selected as one, so it counts as inside with all it draws.
                    let cut_group = |group: Option<&str>| {
                        inside_only
                            && group.is_some()
                            && drawn
                                .iter()
                                .any(|(o, bounds)| o.group.as_deref() == group && !taken(*bounds))
                    };
                    for (object, bounds) in &drawn {
                        if !object.locked
                            && taken(*bounds)
                            && !cut_group(object.group.as_deref())
                            && !ids.contains(&object.id)
                        {
                            ids.push(object.id.clone());
                        }
                    }
                    // Master placeholders compose to no item, so the loop
                    // above cannot marquee-select them in Master View.
                    if editor.ui.master_view && editor.selection.layer.is_none() {
                        for object in &slide.objects {
                            let frame = object.frame;
                            let rect =
                                Rect::from_min_size(pos2(frame.x, frame.y), vec2(frame.w, frame.h));
                            if object.is_placeholder()
                                && !object.editor_hidden
                                && !object.locked
                                && frame.w.is_finite()
                                && frame.h.is_finite()
                                && taken(rect)
                                && !ids.contains(&object.id)
                            {
                                ids.push(object.id.clone());
                            }
                        }
                    }
                }
                editor.selection.set_many(ids);
                editor.expand_selection_groups();
                editor.ui.group_focus = None;
            }
        }
        return;
    }

    if matches!(drag.op, DragOp::RegionMove | DragOp::RegionResize(_)) {
        let scale = t.scale();
        let preview_rect = if is_move {
            compute_drag_frame(&drag, curr_screen, shift_held, scale)
        } else {
            drag.orig_frame
        };
        if primary_released || !primary_down {
            editor.ui.canvas_drag = None;

            if is_move {
                let fx = preview_rect.min.x.round();
                let fy = preview_rect.min.y.round();
                let fw = preview_rect.width().round().max(4.0);
                let fh = preview_rect.height().round().max(4.0);

                let orig_f = drag.orig_frame;
                if fx != orig_f.min.x
                    || fy != orig_f.min.y
                    || fw != orig_f.width()
                    || fh != orig_f.height()
                {
                    if super::question_items::is_item_key(&drag.object_id) {
                        super::question_items::commit(editor, &drag.object_id, preview_rect);
                    } else {
                        editor.run(
                            "question.update_region",
                            serde_json::json!({
                                "slide": editor.selection.slide,
                                "id": drag.object_id,
                                "x": fx,
                                "y": fy,
                                "w": fw,
                                "h": fh,
                            }),
                        );
                    }
                }
            }
        }
        return;
    }

    let custom_state_session = editor
        .editing_custom_state()
        .cloned()
        .filter(|s| s.selected_extra.is_none());
    let custom_state_scale = custom_state_session
        .as_ref()
        .and_then(|s| custom_state_frame_and_scale(editor, s))
        .map_or(1.0, |(_, sc)| sc);
    let scale = t.scale();
    let is_resize = matches!(drag.op, DragOp::Resize { .. });
    let mut resize_bbox: Option<Rect> = None;
    let mut preview_frames: Vec<(String, Rect)> = if !is_move {
        drag.frames.clone()
    } else if is_resize {
        let new_bbox =
            if custom_state_session.is_some() && (custom_state_scale - 1.0).abs() > f32::EPSILON {
                let visual_drag = CanvasDrag {
                    orig_frame: scale_rect_around_center(drag.orig_frame, custom_state_scale),
                    ..drag.clone()
                };
                let new_visual = compute_drag_frame(&visual_drag, curr_screen, shift_held, scale);
                let uw = (new_visual.width() / custom_state_scale).max(4.0);
                let uh = (new_visual.height() / custom_state_scale).max(4.0);
                if uw.is_finite() && uh.is_finite() && new_visual.center().is_finite() {
                    Rect::from_center_size(new_visual.center(), vec2(uw, uh))
                } else {
                    drag.orig_frame
                }
            } else {
                compute_drag_frame(&drag, curr_screen, shift_held, scale)
            };
        resize_bbox = Some(new_bbox);
        scale_frames(drag.orig_frame, new_bbox, &drag.frames)
    } else {
        let preview = compute_drag_frame(&drag, curr_screen, shift_held, scale);
        let dx = preview.min.x - drag.orig_frame.min.x;
        let dy = preview.min.y - drag.orig_frame.min.y;
        drag.frames
            .iter()
            .map(|(id, frame)| {
                (
                    id.clone(),
                    Rect::from_min_size(pos2(frame.min.x + dx, frame.min.y + dy), frame.size()),
                )
            })
            .collect()
    };

    let command_held = ui.input(|i| i.modifiers.command);
    let lines = crate::rulers::snap_lines(&crate::rulers::settings_here(editor));
    if crate::snap::snapping_active(editor.ui.snap_to_guides || !lines.is_empty(), command_held)
        && scale > 0.0
    {
        let threshold = 6.0 / scale;
        let targets = snap_targets(editor, &drag.frames);
        if is_move && !is_resize {
            if let Some(bbox) = frames_rotated_bbox(editor, &preview_frames) {
                let mut result = crate::snap::snap_rect_lines(
                    bbox,
                    &targets,
                    slide_space_rect(editor),
                    threshold,
                    editor.ui.snap_to_guides,
                    &lines,
                );
                let spacing_guides = if editor.ui.snap_to_guides
                    && !(shift_held && matches!(drag.op, DragOp::Move))
                {
                    let spacing = crate::snap::snap_spacing(bbox, &targets, threshold);
                    crate::snap::apply_spacing_fallback(&mut result, spacing)
                } else {
                    Vec::new()
                };
                if shift_held && matches!(drag.op, DragOp::Move) {
                    let delta_x = (curr_screen.x - drag.start_screen.x).abs();
                    let delta_y = (curr_screen.y - drag.start_screen.y).abs();
                    if delta_x >= delta_y {
                        result.offset.y = 0.0;
                        result.guides.retain(|guide| guide.vertical);
                    } else {
                        result.offset.x = 0.0;
                        result.guides.retain(|guide| !guide.vertical);
                    }
                }
                if result.offset != vec2(0.0, 0.0) {
                    for (_, frame) in &mut preview_frames {
                        *frame = Rect::from_min_max(
                            frame.min + result.offset,
                            frame.max + result.offset,
                        );
                    }
                }
                editor.ui.snap_guides = result.guides;
                editor.ui.spacing_guides = spacing_guides;
            }
        } else if is_move && is_resize && drag.frames.len() == 1 && !shift_held {
            editor.ui.spacing_guides.clear();
            // Snapping moves edges on their own, which would break Shift's proportions.
            if let (Some(raw), &DragOp::Resize { handle, rotation }) = (resize_bbox, &drag.op) {
                let scaled_custom_state = custom_state_session.is_some()
                    && (custom_state_scale - 1.0).abs() > f32::EPSILON;
                if (rotation != 0.0 && rotation.is_finite()) || scaled_custom_state {
                    // A rotated object's resize is anchored in its own axes, and a
                    // scaled custom state's unscaled raw frame does not match its
                    // visual edges; snapping `raw` directly would move the anchor.
                    editor.ui.snap_guides.clear();
                } else {
                    let moves_left = matches!(
                        handle,
                        ResizeHandle::Left | ResizeHandle::TopLeft | ResizeHandle::BottomLeft
                    );
                    let moves_right = matches!(
                        handle,
                        ResizeHandle::Right | ResizeHandle::TopRight | ResizeHandle::BottomRight
                    );
                    let moves_top = matches!(
                        handle,
                        ResizeHandle::Top | ResizeHandle::TopLeft | ResizeHandle::TopRight
                    );
                    let moves_bottom = matches!(
                        handle,
                        ResizeHandle::Bottom | ResizeHandle::BottomLeft | ResizeHandle::BottomRight
                    );
                    let moving_x = if moves_left {
                        Some(raw.left())
                    } else if moves_right {
                        Some(raw.right())
                    } else {
                        None
                    };
                    let moving_y = if moves_top {
                        Some(raw.top())
                    } else if moves_bottom {
                        Some(raw.bottom())
                    } else {
                        None
                    };
                    let result = crate::snap::snap_resize_lines(
                        raw,
                        moving_x,
                        moving_y,
                        &targets,
                        slide_space_rect(editor),
                        threshold,
                        editor.ui.snap_to_guides,
                        &lines,
                    );
                    let affects_x = moves_left || moves_right;
                    let affects_y = moves_top || moves_bottom;
                    let mut min = raw.min;
                    let mut max = raw.max;
                    if moves_left {
                        min.x += result.offset.x;
                    }
                    if moves_right {
                        max.x += result.offset.x;
                    }
                    if moves_top {
                        min.y += result.offset.y;
                    }
                    if moves_bottom {
                        max.y += result.offset.y;
                    }
                    let snapped = Rect::from_min_max(min, max);
                    if snapped.width() >= 4.0
                        && snapped.height() >= 4.0
                        && snapped.min.is_finite()
                        && snapped.max.is_finite()
                    {
                        preview_frames = scale_frames(drag.orig_frame, snapped, &drag.frames);
                        editor.ui.snap_guides = result
                            .guides
                            .into_iter()
                            .filter(|guide| if guide.vertical { affects_x } else { affects_y })
                            .collect();
                    } else {
                        editor.ui.snap_guides.clear();
                    }
                }
            }
        } else {
            editor.ui.snap_guides.clear();
            editor.ui.spacing_guides.clear();
        }
    } else {
        editor.ui.snap_guides.clear();
        editor.ui.spacing_guides.clear();
    }

    if primary_released || !primary_down {
        editor.ui.canvas_drag = None;
        editor.ui.snap_guides.clear();
        editor.ui.spacing_guides.clear();

        if is_move {
            let slide = editor.selection.slide.clone();
            if let Some(session) = custom_state_session {
                for ((id, orig), (_, preview)) in drag.frames.iter().zip(&preview_frames) {
                    if id != &session.object_id {
                        continue;
                    }
                    let fx = preview.min.x.round();
                    let fy = preview.min.y.round();
                    let fw = preview.width().round().max(1.0);
                    let fh = preview.height().round().max(1.0);
                    if !fx.is_finite() || !fy.is_finite() || !fw.is_finite() || !fh.is_finite() {
                        continue;
                    }
                    if fx != orig.min.x
                        || fy != orig.min.y
                        || fw != orig.width()
                        || fh != orig.height()
                    {
                        editor.run(
                            "object.patch_state",
                            serde_json::json!({
                                "slide": session.slide_id,
                                "object": session.object_id,
                                "name": session.state_name,
                                "patch": {
                                    "frame": { "x": fx, "y": fy, "w": fw, "h": fh }
                                }
                            }),
                        );
                    }
                }
            } else if drag.alt_duplicate && matches!(drag.op, DragOp::Move) {
                if let Some(((_, orig), (_, preview))) =
                    drag.frames.iter().zip(&preview_frames).next()
                {
                    let dx = (preview.min.x - orig.min.x).round();
                    let dy = (preview.min.y - orig.min.y).round();
                    if dx.is_finite() && dy.is_finite() && (dx != 0.0 || dy != 0.0) {
                        let ids: Vec<String> =
                            drag.frames.iter().map(|(id, _)| id.clone()).collect();
                        if let Some(res) = editor.run(
                            "object.duplicate",
                            serde_json::json!({
                                "slide": slide,
                                "objects": ids,
                                "dx": dx,
                                "dy": dy,
                            }),
                        ) {
                            let new_ids: Vec<String> = res
                                .get("ids")
                                .and_then(|v| v.as_array())
                                .map(|arr| {
                                    arr.iter()
                                        .filter_map(|v| v.as_str().map(str::to_owned))
                                        .collect()
                                })
                                .unwrap_or_default();
                            if !new_ids.is_empty() {
                                editor.selection.set_many(new_ids);
                            }
                        }
                    }
                }
            } else {
                let mut steps: Vec<(String, Json)> = Vec::new();
                for ((id, orig), (_, preview)) in drag.frames.iter().zip(&preview_frames) {
                    let fx = preview.min.x.round();
                    let fy = preview.min.y.round();
                    let fw = preview.width().round().max(4.0);
                    let fh = preview.height().round().max(4.0);
                    if !fx.is_finite() || !fy.is_finite() || !fw.is_finite() || !fh.is_finite() {
                        continue;
                    }
                    if fx != orig.min.x
                        || fy != orig.min.y
                        || fw != orig.width()
                        || fh != orig.height()
                    {
                        steps.push((
                            "object.set_frame".to_owned(),
                            serde_json::json!({
                                "slide": slide,
                                "object": id,
                                "frame": { "x": fx, "y": fy, "w": fw, "h": fh },
                            }),
                        ));
                    }
                }
                if !steps.is_empty() {
                    editor.run_batch(&steps);
                }
            }
        }
    } else if is_move && !drag.alt_duplicate {
        let custom_active = custom_state_session.is_some();
        let orig_visual_min = if custom_active {
            scale_rect_around_center(drag.orig_frame, custom_state_scale).min
        } else {
            drag.orig_frame.min
        };
        for (id, preview) in &preview_frames {
            let visual_preview = if custom_active {
                scale_rect_around_center(*preview, custom_state_scale)
            } else {
                *preview
            };
            let delta = visual_preview.min - orig_visual_min;
            for it in items.iter_mut() {
                if it.hit == Hit::Object(id.clone()) {
                    if it.is_state_extra {
                        if custom_active {
                            it.rect = it.rect.translate(delta);
                        }
                    } else {
                        it.rect = visual_preview;
                    }
                }
            }
        }
    } else if is_move && matches!(drag.op, DragOp::Move) {
        // Alt+drag: the originals stay; outline where the copies will land.
        let accent = coursecraft_render::palette(ui.ctx()).accent;
        let mut painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("canvas_duplicate_ghost"),
        ));
        painter.set_clip_rect(ui.clip_rect());
        for shape in duplicate_ghost_shapes(t, &preview_frames, accent) {
            painter.add(shape);
        }
    }
}

/// Dashed outlines, in screen space, of the frames the Alt+drag copies will get.
fn duplicate_ghost_shapes(
    t: &SlideTransform,
    frames: &[(String, Rect)],
    color: Color32,
) -> Vec<egui::Shape> {
    let mut shapes = Vec::new();
    for (_, frame) in frames {
        let rect = t.to_screen_rect(*frame);
        if !rect.min.x.is_finite() || !rect.max.x.is_finite() {
            continue;
        }
        let corners = [
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
            rect.left_top(),
        ];
        shapes.extend(egui::Shape::dashed_line(
            &corners,
            Stroke::new(1.5, color),
            6.0,
            4.0,
        ));
    }
    shapes
}

#[derive(Debug, Clone, PartialEq)]
enum CropDragOp {
    /// Dragging the whole source under the kept frame.
    Source,
    /// Dragging one of the eight handles of the kept window.
    Handle(crate::crop::CropHandle),
}

/// A pointer drag inside crop mode, in slide pixels from the press position.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CropDrag {
    start_slide: Pos2,
    op: CropDragOp,
    start_edit: crate::crop::CropEdit,
}

/// Hit radius, in screen pixels, for the crop handles.
pub(super) const CROP_HANDLE_HIT_PX: f32 = 7.0;
pub(super) const CROP_HANDLE_SIZE_PX: f32 = 8.0;

/// How the picture being cropped is turned on the slide: rotation, then flips,
/// both about the centre of its frame. Crop mode edits the picture in its own
/// upright frame, so pointer positions go through [`Self::local_point`] and the
/// overlay is drawn through [`Self::world_point`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct CropXform {
    pub(crate) pivot: Pos2,
    pub(crate) rotation: f32,
    pub(crate) flip_h: bool,
    pub(crate) flip_v: bool,
}

impl CropXform {
    fn is_identity(&self) -> bool {
        self.rotation == 0.0 && !self.flip_h && !self.flip_v
    }

    /// Upright picture frame position to its place on the slide.
    pub(crate) fn world_point(&self, point: Pos2) -> Pos2 {
        if self.is_identity() {
            return point;
        }
        let turned = coursecraft_render::rotate_point(point, self.pivot, self.rotation);
        coursecraft_render::flip_point(turned, self.pivot, self.flip_h, self.flip_v)
    }

    /// Slide position to the upright picture frame.
    pub(crate) fn local_point(&self, point: Pos2) -> Pos2 {
        if self.is_identity() {
            return point;
        }
        let flipped = coursecraft_render::flip_point(point, self.pivot, self.flip_h, self.flip_v);
        coursecraft_render::rotate_point(flipped, self.pivot, -self.rotation)
    }

    /// The slide frame of an upright `frame`: same size, centre moved to its
    /// place on the slide.
    pub(crate) fn world_frame(&self, frame: Rect) -> Rect {
        Rect::from_center_size(self.world_point(frame.center()), frame.size())
    }
}

/// The transform of the object in the crop session. Identity when the object is gone.
pub(super) fn crop_xform(editor: &Editor) -> CropXform {
    let identity = CropXform {
        pivot: Pos2::ZERO,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
    };
    let Some(session) = editor.ui.crop_edit.as_ref() else {
        return identity;
    };
    editor
        .session
        .course
        .slide(&session.slide)
        .and_then(|slide| slide.object(&session.object))
        .map_or(identity, |(object, _)| CropXform {
            pivot: pos2(
                object.frame.x + object.frame.w * 0.5,
                object.frame.y + object.frame.h * 0.5,
            ),
            rotation: if object.rotation.is_finite() {
                object.rotation
            } else {
                0.0
            },
            flip_h: object.flip_h,
            flip_v: object.flip_v,
        })
}

/// A screen position on the slide, as the matching screen position in the
/// upright picture frame that crop mode edits in.
pub(super) fn crop_local_screen(editor: &Editor, t: &SlideTransform, screen: Pos2) -> Pos2 {
    let xform = crop_xform(editor);
    if xform.is_identity() {
        return screen;
    }
    t.to_screen_pos(xform.local_point(t.to_slide_pos(screen)))
}

/// The kept window's screen rect for the crop session, if it still applies.
pub(super) fn crop_screen_rect(
    editor: &Editor,
    t: &SlideTransform,
) -> Option<(crate::CropSession, Rect)> {
    let session = editor.ui.crop_edit.clone()?;
    if session.slide != editor.selection.slide {
        return None;
    }
    let kept = t.to_screen_rect(session.edit.frame);
    Some((session, kept))
}

/// Apply a crop drag from the press position to the current pointer.
fn update_crop_drag(
    editor: &mut Editor,
    drag: &CropDrag,
    t: &SlideTransform,
    pointer: Pos2,
    shift: bool,
) {
    let pointer = crop_local_screen(editor, t, pointer);
    let Some(session) = editor.ui.crop_edit.as_mut() else {
        return;
    };
    let delta = t.to_slide_pos(pointer) - drag.start_slide;
    if !delta.x.is_finite() || !delta.y.is_finite() {
        return;
    }
    session.edit = match drag.op {
        CropDragOp::Source => drag.start_edit.drag_source(delta),
        CropDragOp::Handle(handle) => {
            drag.start_edit
                .drag_handle(handle, delta, shift && handle.is_corner())
        }
    };
    editor.ui.snap_guides.clear();
    editor.ui.spacing_guides.clear();
}

/// Press handling in crop mode: start a handle or source drag, or leave on a
/// click outside the picture. Returns true when the press was used.
fn crop_press(editor: &mut Editor, pos: Pos2, t: &SlideTransform) -> bool {
    let Some((session, kept)) = crop_screen_rect(editor, t) else {
        return false;
    };
    let pos = crop_local_screen(editor, t, pos);
    if let Some(handle) = crate::crop::CropHandle::at(kept, pos, CROP_HANDLE_HIT_PX) {
        editor.ui.canvas_drag = None;
        let drag = CropDrag {
            start_slide: t.to_slide_pos(pos),
            op: CropDragOp::Handle(handle),
            start_edit: session.edit,
        };
        editor.ui.crop_drag = Some(drag);
        return true;
    }
    if kept.contains(pos) {
        editor.ui.canvas_drag = None;
        editor.ui.crop_drag = Some(CropDrag {
            start_slide: t.to_slide_pos(pos),
            op: CropDragOp::Source,
            start_edit: session.edit,
        });
        return true;
    }
    // Clicking outside the kept area applies, like clicking away from the
    // in-place text editor.
    editor.ui.crop_drag = None;
    editor.apply_crop();
    true
}

/// Keyboard and pointer input while cropping.
///
/// Enter applies, Escape (handled by the caller) cancels, a press starts a
/// handle or source drag, and the drag follows the pointer until release.
pub(super) fn crop_input(
    editor: &mut Editor,
    ui: &Ui,
    t: &SlideTransform,
    pointer: Option<Pos2>,
    canvas_rect: Rect,
    pointer_in_hud: bool,
) {
    let (enter, released, down, pressed, shift) = ui.input(|i| {
        (
            i.key_pressed(egui::Key::Enter) && !i.modifiers.command && !i.modifiers.ctrl,
            i.pointer.primary_released(),
            i.pointer.primary_down(),
            i.pointer.primary_pressed(),
            i.modifiers.shift,
        )
    });
    if enter {
        editor.apply_crop();
        return;
    }
    if released {
        editor.ui.crop_drag = None;
        return;
    }
    if pressed
        && editor.ui.crop_drag.is_none()
        && let Some(pos) = pointer
        // A press in the inspector or another panel is not a canvas press; only
        // presses on the canvas, not over a window or popup, can start a drag or
        // click away to apply.
        && canvas_rect.contains(pos)
        && !pointer_in_hud
    {
        crop_press(editor, pos, t);
        return;
    }
    if down && let (Some(drag), Some(pos)) = (editor.ui.crop_drag.clone(), pointer) {
        update_crop_drag(editor, &drag, t, pos, shift);
    }
    let rotation = crop_xform(editor).rotation;
    if let Some(drag) = editor.ui.crop_drag.as_ref() {
        ui.ctx().set_cursor_icon(crop_cursor(&drag.op, rotation));
    } else if let Some(pos) = pointer
        && canvas_rect.contains(pos)
        && !pointer_in_hud
        && let Some(op) = crop_hover_op(editor, t, pos)
    {
        let cursor = match op {
            CropDragOp::Source => CursorIcon::Grab,
            CropDragOp::Handle(_) => crop_cursor(&op, rotation),
        };
        ui.ctx().set_cursor_icon(cursor);
    }
}

/// What a press at `pos` would drag in crop mode, if anything.
fn crop_hover_op(editor: &Editor, t: &SlideTransform, pos: Pos2) -> Option<CropDragOp> {
    let (_, kept) = crop_screen_rect(editor, t)?;
    let pos = crop_local_screen(editor, t, pos);
    if let Some(handle) = crate::crop::CropHandle::at(kept, pos, CROP_HANDLE_HIT_PX) {
        Some(CropDragOp::Handle(handle))
    } else {
        kept.contains(pos).then_some(CropDragOp::Source)
    }
}

/// The cursor of a crop drag: a closed hand to pan the source, the matching
/// resize cursor (turned with the picture) for a handle.
fn crop_cursor(op: &CropDragOp, rotation: f32) -> CursorIcon {
    use crate::crop::CropHandle;
    let handle = match op {
        CropDragOp::Source => return CursorIcon::Grabbing,
        CropDragOp::Handle(handle) => *handle,
    };
    let handle = match handle {
        CropHandle::TopLeft => ResizeHandle::TopLeft,
        CropHandle::Top => ResizeHandle::Top,
        CropHandle::TopRight => ResizeHandle::TopRight,
        CropHandle::Right => ResizeHandle::Right,
        CropHandle::BottomRight => ResizeHandle::BottomRight,
        CropHandle::Bottom => ResizeHandle::Bottom,
        CropHandle::BottomLeft => ResizeHandle::BottomLeft,
        CropHandle::Left => ResizeHandle::Left,
    };
    handle_cursor(handle, rotation)
}
