//! Handle geometry, coordinate transforms, and hit testing on the canvas.

use super::drag_handles::ResizeHandle;
use super::inline_edit::{start_extra_inline_edit, start_inline_edit, start_table_cell_edit};
use super::path_edit::{path_edit_double_click, start_path_edit};
use crate::{Editor, EditorRequest, PendingImagePick};
use coursecraft_course::{Course, Object, ObjectKind, PlaceholderKind, QuestionKind};
use coursecraft_render::{DrawItem, Hit, SlideTransform, Visual};
use egui::{CursorIcon, Pos2, Rect, Ui, pos2, vec2};

/// Hit area of a resize handle in screen pixels. The drawn square stays 8 px.
pub(crate) const HANDLE_HIT_PX: f32 = 12.0;

/// The slide-space rect of one table cell, including its spans.
pub(crate) fn table_cell_slide_rect(
    object: &coursecraft_course::Object,
    row: usize,
    column: usize,
) -> Option<Rect> {
    let ObjectKind::Table { columns, rows, .. } = &object.kind else {
        return None;
    };
    let cell = rows.get(row)?.cells.get(column)?;
    let col_offsets = coursecraft_course::table_fraction_offsets(columns);
    let heights: Vec<f32> = rows.iter().map(|line| line.height).collect();
    let row_offsets = coursecraft_course::table_fraction_offsets(&heights);
    let col_end = column.saturating_add(usize::from(cell.col_span.max(1)));
    let row_end = row.saturating_add(usize::from(cell.row_span.max(1)));
    let (left, _) = *col_offsets.get(column)?;
    let (_, right) = *col_offsets.get(col_end.saturating_sub(1))?;
    let (top, _) = *row_offsets.get(row)?;
    let (_, bottom) = *row_offsets.get(row_end.saturating_sub(1))?;
    let rect = Rect::from_min_max(
        pos2(
            object.frame.x + left * object.frame.w,
            object.frame.y + top * object.frame.h,
        ),
        pos2(
            object.frame.x + right * object.frame.w,
            object.frame.y + bottom * object.frame.h,
        ),
    );
    rect.is_positive().then_some(rect)
}

/// The slide-space rect of a range of table cells `(row, column, rows, columns)`.
pub(super) fn table_range_slide_rect(
    object: &coursecraft_course::Object,
    (row, column, row_count, column_count): (usize, usize, usize, usize),
) -> Option<Rect> {
    let ObjectKind::Table { columns, rows, .. } = &object.kind else {
        return None;
    };
    let col_offsets = coursecraft_course::table_fraction_offsets(columns);
    let heights: Vec<f32> = rows.iter().map(|line| line.height).collect();
    let row_offsets = coursecraft_course::table_fraction_offsets(&heights);
    let (left, _) = *col_offsets.get(column)?;
    let (_, right) = *col_offsets.get(column.saturating_add(column_count).checked_sub(1)?)?;
    let (top, _) = *row_offsets.get(row)?;
    let (_, bottom) = *row_offsets.get(row.saturating_add(row_count).checked_sub(1)?)?;
    let rect = Rect::from_min_max(
        pos2(
            object.frame.x + left * object.frame.w,
            object.frame.y + top * object.frame.h,
        ),
        pos2(
            object.frame.x + right * object.frame.w,
            object.frame.y + bottom * object.frame.h,
        ),
    );
    rect.is_positive().then_some(rect)
}

/// Find the table cell under a slide-space point, returning its merge anchor.
pub(super) fn table_cell_at_point(
    object: &coursecraft_course::Object,
    point: Pos2,
) -> Option<(usize, usize)> {
    let ObjectKind::Table { columns, rows, .. } = &object.kind else {
        return None;
    };
    if !point.x.is_finite()
        || !point.y.is_finite()
        || object.frame.w <= 0.0
        || object.frame.h <= 0.0
    {
        return None;
    }
    let x = (point.x - object.frame.x) / object.frame.w;
    let y = (point.y - object.frame.y) / object.frame.h;
    if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
        return None;
    }
    let col_offsets = coursecraft_course::table_fraction_offsets(columns);
    let heights: Vec<f32> = rows.iter().map(|line| line.height).collect();
    let row_offsets = coursecraft_course::table_fraction_offsets(&heights);
    let column = col_offsets.iter().position(|(_, end)| x <= *end + 1e-6)?;
    let row = row_offsets.iter().position(|(_, end)| y <= *end + 1e-6)?;
    coursecraft_course::table_cell_owners(rows, columns.len())
        .get(row)
        .and_then(|line| line.get(column))
        .copied()
        .flatten()
}

/// Screen pixels along a selected table's frame where a press still moves the
/// table while its cells are being selected.
const TABLE_EDGE_MOVE_PX: f32 = 6.0;

/// The cell a press at `start_pos` (screen) starts a cell drag from: in
/// cell-selection mode, when the one selected object is a table with a
/// selected cell, as `(object, cell)`. A press on the frame's edge is left to
/// move the table.
pub(super) fn table_cell_press(
    editor: &Editor,
    t: &SlideTransform,
    start_pos: Pos2,
) -> Option<(String, (usize, usize))> {
    if editor.selection.is_multi() || editor.ui.table_cell.is_none() {
        return None;
    }
    let object_id = editor.selection.object.clone()?;
    let slide = editor.session.course.slide(&editor.selection.slide)?;
    let (object, _) = slide.object(&object_id)?;
    if !matches!(object.kind, ObjectKind::Table { .. }) {
        return None;
    }
    let scale = t.scale();
    let edge = if scale.is_finite() && scale > 0.0 {
        TABLE_EDGE_MOVE_PX / scale
    } else {
        TABLE_EDGE_MOVE_PX
    };
    let inner = Rect::from_min_size(
        pos2(object.frame.x, object.frame.y),
        vec2(object.frame.w, object.frame.h),
    )
    .shrink(edge);
    let point = t.to_slide_pos(start_pos);
    if !inner.is_positive() || !inner.contains(point) {
        return None;
    }
    table_cell_at_point(object, point).map(|cell| (object_id, cell))
}

/// Shift+Arrow in cell-selection mode: move the range's focus corner one
/// step, past any merged cell that would leave the range unchanged. Returns
/// whether the selected table took the key.
pub(crate) fn extend_table_cells(
    editor: &mut Editor,
    rows_step: isize,
    columns_step: isize,
) -> bool {
    if editor.selection.is_multi() {
        return false;
    }
    let Some(anchor) = editor.ui.table_cell else {
        return false;
    };
    let Some(object) = editor.selection.object.as_deref().and_then(|id| {
        editor
            .session
            .course
            .slide(&editor.selection.slide)
            .and_then(|slide| slide.object(id))
            .map(|(object, _)| object)
    }) else {
        return false;
    };
    let ObjectKind::Table { columns, rows, .. } = &object.kind else {
        return false;
    };
    let before =
        crate::ui_state::table_cell_range(rows, columns.len(), anchor, editor.ui.table_cell_focus);
    if before.is_none() {
        // The anchor row or column no longer exists (the table changed under
        // it): drop the stale selection and keep the key, so Shift+Arrow does
        // not fall through to nudging the whole table.
        editor.ui.set_table_cell(None);
        return true;
    }
    let mut focus = editor.ui.table_cell_focus.unwrap_or(anchor);
    loop {
        let next = (
            focus.0.saturating_add_signed(rows_step),
            focus.1.saturating_add_signed(columns_step),
        );
        if next == focus || next.0 >= rows.len() || next.1 >= columns.len() {
            break;
        }
        focus = next;
        if crate::ui_state::table_cell_range(rows, columns.len(), anchor, Some(focus)) != before {
            break;
        }
    }
    editor.ui.table_cell_focus = (focus != anchor).then_some(focus);
    true
}

/// The next visible cell after `(row, column)`, wrapping within the table.
pub(super) fn table_next_cell(
    object: &coursecraft_course::Object,
    row: usize,
    column: usize,
    forward: bool,
) -> Option<(usize, usize)> {
    let ObjectKind::Table { columns, rows, .. } = &object.kind else {
        return None;
    };
    let owners = coursecraft_course::table_cell_owners(rows, columns.len());
    let mut visible = Vec::new();
    for (row_index, line) in owners.iter().enumerate() {
        for (column_index, owner) in line.iter().enumerate() {
            if *owner == Some((row_index, column_index)) {
                visible.push((row_index, column_index));
            }
        }
    }
    if visible.is_empty() {
        return None;
    }
    let current = owners
        .get(row)
        .and_then(|line| line.get(column))
        .copied()
        .flatten()
        .unwrap_or((row, column));
    let index = visible.iter().position(|cell| *cell == current)?;
    let next = if forward {
        (index + 1) % visible.len()
    } else if index == 0 {
        visible.len().saturating_sub(1)
    } else {
        index - 1
    };
    visible.get(next).copied()
}

/// Whether `handle` sits on the line of a straight line frame (under 2 slide px high or
/// wide; the line tool makes 1 px frames). Such handles are hidden and cannot be grabbed, so a drag of the
/// middle of the line moves it.
pub(super) fn handle_on_line(handle: ResizeHandle, frame: Rect) -> bool {
    let flat_h = frame.height() < 2.0;
    let flat_w = frame.width() < 2.0;
    (flat_h && matches!(handle, ResizeHandle::Top | ResizeHandle::Bottom))
        || (flat_w && matches!(handle, ResizeHandle::Left | ResizeHandle::Right))
}

/// The resize cursor for `handle` on a frame turned by `rotation` degrees: the
/// handle angle plus the rotation, snapped to the nearest of the four cursors.
pub(crate) fn handle_cursor(handle: ResizeHandle, rotation: f32) -> CursorIcon {
    let base = match handle {
        ResizeHandle::Right => 0.0_f32,
        ResizeHandle::BottomRight => 45.0,
        ResizeHandle::Bottom => 90.0,
        ResizeHandle::BottomLeft => 135.0,
        ResizeHandle::Left => 180.0,
        ResizeHandle::TopLeft => 225.0,
        ResizeHandle::Top => 270.0,
        ResizeHandle::TopRight => 315.0,
    };
    let rotation = if rotation.is_finite() { rotation } else { 0.0 };
    cursor_for_angle(base + rotation)
}

/// The resize cursor along a direction of `angle` degrees (0 is rightwards,
/// clockwise on screen), snapped to the nearest of the four resize cursors.
pub(super) fn cursor_for_angle(angle: f32) -> CursorIcon {
    let angle = angle.rem_euclid(180.0);
    match ((angle / 45.0).round() as i32).rem_euclid(4) {
        0 => CursorIcon::ResizeHorizontal,
        1 => CursorIcon::ResizeNwSe,
        2 => CursorIcon::ResizeVertical,
        _ => CursorIcon::ResizeNeSw,
    }
}

pub(super) fn get_handle_centers(screen_rect: Rect) -> [(ResizeHandle, Pos2); 8] {
    [
        (ResizeHandle::TopLeft, screen_rect.left_top()),
        (
            ResizeHandle::Top,
            pos2(screen_rect.center().x, screen_rect.top()),
        ),
        (ResizeHandle::TopRight, screen_rect.right_top()),
        (
            ResizeHandle::Right,
            pos2(screen_rect.right(), screen_rect.center().y),
        ),
        (ResizeHandle::BottomRight, screen_rect.right_bottom()),
        (
            ResizeHandle::Bottom,
            pos2(screen_rect.center().x, screen_rect.bottom()),
        ),
        (ResizeHandle::BottomLeft, screen_rect.left_bottom()),
        (
            ResizeHandle::Left,
            pos2(screen_rect.left(), screen_rect.center().y),
        ),
    ]
}

/// Screen-space handle centres on a rotated frame.
pub(super) fn rotated_handle_centers(
    screen_rect: Rect,
    rotation: f32,
) -> [(ResizeHandle, Pos2); 8] {
    let centre = screen_rect.center();
    get_handle_centers(screen_rect).map(|(handle, point)| {
        (
            handle,
            coursecraft_render::rotate_point(point, centre, rotation),
        )
    })
}

/// The small rotation handle above a rotated frame's top edge.
pub(super) fn rotate_handle_center(screen_rect: Rect, rotation: f32) -> Pos2 {
    let centre = screen_rect.center();
    let top = coursecraft_render::rotate_point(
        pos2(screen_rect.center().x, screen_rect.top()),
        centre,
        rotation,
    );
    let radians = rotation.to_radians();
    top + vec2(radians.sin(), -radians.cos()) * 20.0
}

pub(super) fn selection_frames(editor: &Editor) -> Vec<(String, Rect)> {
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return Vec::new();
    };
    editor
        .selection
        .ids()
        .into_iter()
        .filter_map(|id| {
            slide.object(&id).map(|(object, _)| {
                (
                    id,
                    Rect::from_min_size(
                        pos2(object.frame.x, object.frame.y),
                        vec2(object.frame.w, object.frame.h),
                    ),
                )
            })
        })
        .collect()
}

pub(super) fn frames_bbox(frames: &[(String, Rect)]) -> Option<Rect> {
    let mut iter = frames.iter().map(|(_, rect)| *rect);
    let first = iter.next()?;
    Some(iter.fold(first, |acc, rect| acc.union(rect)))
}

/// The union of the selected frames' rotated bounding boxes.
pub(super) fn frames_rotated_bbox(editor: &Editor, frames: &[(String, Rect)]) -> Option<Rect> {
    let slide = editor.session.course.slide(&editor.selection.slide)?;
    let mut bbox: Option<Rect> = None;
    for (id, frame) in frames {
        let rotation = slide.object(id).map_or(0.0, |(object, _)| {
            coursecraft_course::normalize_rotation(object.rotation)
        });
        let centre = frame.center();
        let corners = [
            frame.left_top(),
            frame.right_top(),
            frame.right_bottom(),
            frame.left_bottom(),
        ];
        let mut min = pos2(f32::INFINITY, f32::INFINITY);
        let mut max = pos2(f32::NEG_INFINITY, f32::NEG_INFINITY);
        for corner in corners {
            let corner = coursecraft_render::rotate_point(corner, centre, rotation);
            min.x = min.x.min(corner.x);
            min.y = min.y.min(corner.y);
            max.x = max.x.max(corner.x);
            max.y = max.y.max(corner.y);
        }
        let bounds = Rect::from_min_max(min, max);
        bbox = Some(bbox.map_or(bounds, |current| current.union(bounds)));
    }
    bbox
}

fn finite_frame(frame: &coursecraft_course::Rect) -> bool {
    [frame.x, frame.y, frame.w, frame.h]
        .iter()
        .all(|value| value.is_finite())
}

/// Slide-space frames of the objects the moving selection can snap to.
pub(super) fn snap_targets(editor: &Editor, moving: &[(String, Rect)]) -> Vec<Rect> {
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return Vec::new();
    };
    let objects: Vec<&coursecraft_course::Object> = match editor.selection.layer.as_deref() {
        Some(lid) => slide
            .layer(lid)
            .map(|layer| layer.objects.iter().collect())
            .unwrap_or_default(),
        None => slide.objects.iter().collect(),
    };
    objects
        .into_iter()
        .filter(|object| !moving.iter().any(|(id, _)| id == &object.id))
        .filter(|object| finite_frame(&object.frame))
        .map(|object| {
            let frame = Rect::from_min_size(
                pos2(object.frame.x, object.frame.y),
                vec2(object.frame.w, object.frame.h),
            );
            let rotation = coursecraft_course::normalize_rotation(object.rotation);
            if rotation == 0.0 {
                return frame;
            }
            let centre = frame.center();
            let corners = [
                frame.left_top(),
                frame.right_top(),
                frame.right_bottom(),
                frame.left_bottom(),
            ];
            let mut min = pos2(f32::INFINITY, f32::INFINITY);
            let mut max = pos2(f32::NEG_INFINITY, f32::NEG_INFINITY);
            for corner in corners {
                let corner = coursecraft_render::rotate_point(corner, centre, rotation);
                min.x = min.x.min(corner.x);
                min.y = min.y.min(corner.y);
                max.x = max.x.max(corner.x);
                max.y = max.y.max(corner.y);
            }
            Rect::from_min_max(min, max)
        })
        .collect()
}

pub(super) fn slide_space_rect(editor: &Editor) -> Rect {
    let size = editor.session.course.slide_size;
    Rect::from_min_size(pos2(0.0, 0.0), vec2(size.w as f32, size.h as f32))
}

pub(super) fn selection_handle_avoid_zones(
    editor: &Editor,
    t: &SlideTransform,
    items: &[DrawItem],
) -> (Option<Rect>, Vec<Rect>) {
    let ids = editor.selection.ids();
    if ids.is_empty() {
        return (None, Vec::new());
    }
    let mut bbox: Option<Rect> = None;
    for id in &ids {
        let Some(item) = items.iter().find(|it| it.hit == Hit::Object(id.clone())) else {
            continue;
        };
        let bounds = coursecraft_render::item_bounds(item);
        bbox = Some(match bbox {
            Some(current) => current.union(bounds),
            None => bounds,
        });
    }
    let Some(bbox) = bbox else {
        return (None, Vec::new());
    };
    let screen_rect = t.to_screen_rect(bbox);
    let single_item_live: Option<DrawItem> = if editor.selection.is_multi() {
        None
    } else if let Some(id) = editor.selection.object.as_ref()
        && let Some(item) = items
            .iter()
            .find(|item| item.hit == Hit::Object(id.clone()))
    {
        let mut live = item.clone();
        if let Some(live_rect) = editor.ui.inline_edit_live_rect
            && editor.ui.inline_edit.as_ref().is_some_and(|edit| {
                edit.object == *id && edit.extra_id.is_none() && edit.cell.is_none()
            })
        {
            live.rect = live_rect;
        }
        Some(live)
    } else {
        None
    };
    let single_item = single_item_live.as_ref();
    let mut centers: Vec<Pos2> = match single_item {
        Some(item) => rotated_handle_centers(t.to_screen_rect(item.rect), item.rotation)
            .into_iter()
            .map(|(_, pos)| pos)
            .collect(),
        None => get_handle_centers(screen_rect)
            .into_iter()
            .map(|(_, pos)| pos)
            .collect(),
    };
    if let Some(item) = single_item {
        centers.push(rotate_handle_center(
            t.to_screen_rect(item.rect),
            item.rotation,
        ));
    }
    let zones = centers
        .into_iter()
        .map(|center| Rect::from_center_size(center, vec2(12.0, 12.0)))
        .collect();
    (Some(screen_rect), zones)
}

fn resolved_parent_transform(parent: &Object, state_name: &str) -> (f32, bool, bool) {
    let state_def = parent.states.iter().find(|s| s.name == state_name);
    let rot = state_def
        .and_then(|s| s.rotation)
        .unwrap_or(parent.rotation);
    let flip_h = state_def.and_then(|s| s.flip_h).unwrap_or(parent.flip_h);
    let flip_v = state_def.and_then(|s| s.flip_v).unwrap_or(parent.flip_v);
    (coursecraft_course::normalize_rotation(rot), flip_h, flip_v)
}

pub(super) fn rotate_point_2d(pt: Pos2, center: Pos2, degrees: f32) -> Pos2 {
    if degrees.abs() <= 0.0001 {
        return pt;
    }
    let rad = degrees.to_radians();
    let (sin, cos) = rad.sin_cos();
    let dx = pt.x - center.x;
    let dy = pt.y - center.y;
    pos2(
        center.x + dx * cos - dy * sin,
        center.y + dx * sin + dy * cos,
    )
}

fn flip_point_2d(pt: Pos2, center: Pos2, flip_h: bool, flip_v: bool) -> Pos2 {
    pos2(
        if flip_h { 2.0 * center.x - pt.x } else { pt.x },
        if flip_v { 2.0 * center.y - pt.y } else { pt.y },
    )
}

pub(crate) fn state_extra_world_geometry(
    parent: &Object,
    state_name: &str,
    extra: &coursecraft_course::StateExtra,
) -> (Rect, f32) {
    let pf = parent.resolved_frame(state_name);
    let parent_rect = Rect::from_min_size(pos2(pf.x, pf.y), vec2(pf.w, pf.h));
    let (parent_rot, parent_flip_h, parent_flip_v) = resolved_parent_transform(parent, state_name);
    let unrotated = Rect::from_min_size(
        pos2(pf.x + extra.frame.x, pf.y + extra.frame.y),
        vec2(extra.frame.w.max(1.0), extra.frame.h.max(1.0)),
    );
    let parent_center = parent_rect.center();
    let extra_center = flip_point_2d(
        rotate_point_2d(unrotated.center(), parent_center, parent_rot),
        parent_center,
        parent_flip_h,
        parent_flip_v,
    );
    let world_rect = Rect::from_center_size(extra_center, unrotated.size());
    let flip_sign = if parent_flip_h ^ parent_flip_v {
        -1.0
    } else {
        1.0
    };
    let extra_rot = coursecraft_course::normalize_rotation(extra.rotation);
    let world_rot = coursecraft_course::normalize_rotation(parent_rot + flip_sign * extra_rot);
    (world_rect, world_rot)
}

pub(crate) fn world_to_extra_frame(
    parent: &Object,
    state_name: &str,
    world_rect: Rect,
) -> coursecraft_course::Rect {
    let pf = parent.resolved_frame(state_name);
    let parent_center = pos2(pf.x + pf.w * 0.5, pf.y + pf.h * 0.5);
    let (parent_rot, parent_flip_h, parent_flip_v) = resolved_parent_transform(parent, state_name);
    let unflipped = flip_point_2d(
        world_rect.center(),
        parent_center,
        parent_flip_h,
        parent_flip_v,
    );
    let unrotated_center = rotate_point_2d(unflipped, parent_center, -parent_rot);
    let w = world_rect.width().round().max(1.0);
    let h = world_rect.height().round().max(1.0);
    coursecraft_course::Rect {
        x: (unrotated_center.x - w * 0.5 - pf.x).round(),
        y: (unrotated_center.y - h * 0.5 - pf.y).round(),
        w,
        h,
    }
}

pub(super) fn world_to_extra_rotation(parent: &Object, state_name: &str, world_rot: f32) -> f32 {
    let (parent_rot, parent_flip_h, parent_flip_v) = resolved_parent_transform(parent, state_name);
    let flip_sign = if parent_flip_h ^ parent_flip_v {
        -1.0
    } else {
        1.0
    };
    coursecraft_course::normalize_rotation(flip_sign * (world_rot - parent_rot))
}

pub(crate) fn pick_state_extra(editor: &Editor, slide_pos: Pos2) -> Option<(String, Rect, f32)> {
    let session = editor.editing_custom_state()?;
    let slide = editor.session.course.slide(&session.slide_id)?;
    let (parent, _) = slide.object(&session.object_id)?;
    let state = parent
        .states
        .iter()
        .find(|s| s.name == session.state_name)?;
    for extra in state.extras.iter().rev() {
        let (world_rect, world_rot) = state_extra_world_geometry(parent, &state.name, extra);
        let local_pos = rotate_point_2d(slide_pos, world_rect.center(), -world_rot);
        if world_rect.contains(local_pos) {
            return Some((extra.id.clone(), world_rect, world_rot));
        }
    }
    None
}

pub(super) fn selected_state_extra_geometry(editor: &Editor) -> Option<(String, Rect, f32)> {
    let session = editor.editing_custom_state()?;
    let extra_id = session.selected_extra.as_ref()?;
    let slide = editor.session.course.slide(&session.slide_id)?;
    let (parent, _) = slide.object(&session.object_id)?;
    let state = parent
        .states
        .iter()
        .find(|s| s.name == session.state_name)?;
    let extra = state.extras.iter().find(|ex| &ex.id == extra_id)?;
    let (world_rect, world_rot) = state_extra_world_geometry(parent, &state.name, extra);
    Some((extra.id.clone(), world_rect, world_rot))
}

pub(super) fn is_locked(editor: &Editor, id: &str) -> bool {
    editor
        .session
        .course
        .slide(&editor.selection.slide)
        .and_then(|s| s.object(id))
        .is_some_and(|(o, _)| o.locked)
}

/// Whether `id` is a spotlight linked to targets: its frame follows them, so the canvas gives it
/// no move or resize handles (a standalone spotlight keeps them).
pub(super) fn is_linked_spotlight(editor: &Editor, id: &str) -> bool {
    editor
        .session
        .course
        .slide(&editor.selection.slide)
        .and_then(|s| s.object(id))
        .is_some_and(|(o, _)| matches!(&o.kind, ObjectKind::Spotlight { targets, .. } if !targets.is_empty()))
}

/// How near a spotlight's hole outline a click picks the spotlight, in screen pixels.
pub(crate) const SPOTLIGHT_OUTLINE_HIT_PX: f32 = 6.0;

/// One hole outline of a spotlight on the canvas, in slide coordinates.
pub(super) struct SpotlightOutline {
    /// The hole's outer contour (closed).
    pub contour: Vec<Pos2>,
    /// The frame of the target the hole follows; `None` for a standalone spotlight.
    pub target: Option<Rect>,
}

/// The hole outlines of the spotlights on the focused layer (the base when none), at rest,
/// topmost spotlight last. Spotlights hidden in the editor are left out; `only` keeps just
/// those ids.
pub(super) fn spotlight_outlines(
    course: &Course,
    selection: &crate::Selection,
    only: Option<&[String]>,
    pixels_per_unit: f32,
) -> Vec<SpotlightOutline> {
    let Some(slide) = course.slide(&selection.slide) else {
        return Vec::new();
    };
    let objects = match selection.layer.as_deref() {
        Some(lid) => slide.layer(lid).map_or(&[][..], |l| l.objects.as_slice()),
        None => slide.objects.as_slice(),
    };
    let mut out = Vec::new();
    for obj in objects {
        if !matches!(obj.kind, ObjectKind::Spotlight { .. })
            || obj.editor_hidden
            || only.is_some_and(|ids| !ids.iter().any(|id| id == &obj.id))
        {
            continue;
        }
        let Some(holes) = coursecraft_logic::spotlight_rest_holes(
            slide,
            selection.layer.as_deref(),
            obj,
            course.slide_size,
        ) else {
            continue;
        };
        for (target, hole) in holes {
            let contour: Vec<Pos2> =
                coursecraft_render::spotlight::hole_contour_with_detail(&hole, pixels_per_unit)
                    .into_iter()
                    .map(|(x, y)| pos2(x, y))
                    .collect();
            if contour.len() < 2 {
                continue;
            }
            let target = target.and_then(|id| {
                let frame = slide.object(&id).map(|(o, _)| o.frame).or_else(|| {
                    slide
                        .group(&id)
                        .and_then(|(_, owner)| slide.group_frame(&id, owner))
                })?;
                let r = Rect::from_min_size(pos2(frame.x, frame.y), vec2(frame.w, frame.h));
                (r.min.is_finite() && r.max.is_finite()).then_some(r)
            });
            out.push(SpotlightOutline { contour, target });
        }
    }
    out
}

/// Distance from `p` to the closed polyline `contour`.
fn distance_to_contour(p: Pos2, contour: &[Pos2]) -> f32 {
    let mut best = f32::INFINITY;
    for (i, a) in contour.iter().enumerate() {
        let b = contour.get(i + 1).or_else(|| contour.first()).unwrap_or(a);
        let ab = *b - *a;
        let len2 = ab.length_sq();
        let t = if len2 > 0.0 {
            ((p - *a).dot(ab) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let d = (p - (*a + ab * t)).length();
        if d.is_finite() {
            best = best.min(d);
        }
    }
    best
}

/// Spotlight `id` when it is selected, not locked, and its hole outline passes within
/// [`SPOTLIGHT_OUTLINE_HIT_PX`] of `slide_pos` outside the target the hole follows (a press
/// on the target's own border stays the target's). The veil itself never takes a hit.
fn spotlight_outline_hit(
    course: &Course,
    selection: &crate::Selection,
    id: &str,
    slide_pos: Pos2,
    scale: f32,
    ppp: f32,
) -> Option<(String, Rect)> {
    if !selection.contains(id) {
        return None;
    }
    let (obj, _) = course.slide(&selection.slide)?.object(id)?;
    if obj.locked {
        return None;
    }
    let tolerance = if scale.is_finite() && scale > 0.0 {
        SPOTLIGHT_OUTLINE_HIT_PX / scale
    } else {
        SPOTLIGHT_OUTLINE_HIT_PX
    };
    let only = [id.to_owned()];
    let hit = spotlight_outlines(course, selection, Some(&only), scale * ppp)
        .iter()
        .any(|o| {
            distance_to_contour(slide_pos, &o.contour) <= tolerance
                && !o.target.is_some_and(|t| t.contains(slide_pos))
        });
    let f = obj.frame;
    hit.then(|| {
        (
            id.to_owned(),
            Rect::from_min_size(pos2(f.x, f.y), vec2(f.w, f.h)),
        )
    })
}

/// A geometry-only item for a master placeholder: placeholders compose to
/// no draw item (the canvas paints their dashed hint instead), but the
/// selection outline, resize/rotate handles and marquee tests need the
/// rect/rotation answers a real item would give. Never painted.
pub(super) fn placeholder_item(object: &Object) -> Option<DrawItem> {
    if !object.is_placeholder() || object.editor_hidden {
        return None;
    }
    let frame = object.frame;
    if !frame.w.is_finite() || !frame.h.is_finite() {
        return None;
    }
    Some(DrawItem {
        hit: Hit::Object(object.id.clone()),
        rect: Rect::from_min_size(pos2(frame.x, frame.y), vec2(frame.w, frame.h)),
        visual: Visual::HotspotMarker,
        dimmed: false,
        opacity: 1.0,
        clip: None,
        rotation: coursecraft_course::normalize_rotation(object.rotation),
        flip_h: object.flip_h,
        flip_v: object.flip_v,
        shadow: None,
        glow: None,
        media_time_ms: None,
        links: Vec::new(),
        show_table_overflow: false,
        clip_rect: None,
        mark: None,
        is_state_extra: false,
        anim: coursecraft_render::AnimLook::IDENTITY,
        group_anim: None,
        stretch: false,
    })
}

pub(super) fn pick_object(
    course: &Course,
    selection: &crate::Selection,
    slide_pos: Pos2,
    items: &[DrawItem],
    scale: f32,
    ppp: f32,
) -> Option<(String, Rect)> {
    let slide = course.slide(&selection.slide)?;
    // In Master View a placeholder keeps its place in the master's object
    // order: note the topmost one under the point so the item loop below
    // can let it win over lower base objects (but never over layer or
    // question items, which draw above the base).
    let placeholder_hit: Option<(usize, String, Rect)> =
        if course.master(&selection.slide).is_some() && selection.layer.is_none() {
            slide
                .objects
                .iter()
                .enumerate()
                .rev()
                .find_map(|(index, object)| {
                    let frame = object.frame;
                    let rect = Rect::from_min_size(pos2(frame.x, frame.y), vec2(frame.w, frame.h));
                    (object.is_placeholder()
                        && !object.editor_hidden
                        && !object.locked
                        && frame.w.is_finite()
                        && frame.h.is_finite()
                        && rect.contains(slide_pos))
                    .then(|| (index, object.id.clone(), rect))
                })
        } else {
            None
        };
    for item in items.iter().rev() {
        // The veil passes clicks to what is below; only a selected spotlight's hole
        // outline, in its place in the drawing order, picks it.
        if let Visual::Spotlight { object, .. } = &item.visual {
            if let Some(hit) =
                spotlight_outline_hit(course, selection, object, slide_pos, scale, ppp)
            {
                return Some(hit);
            }
            continue;
        }
        if let Some(layer_id) = selection.layer.as_deref() {
            let in_layer = matches!(&item.hit, Hit::Object(id)
                if slide
                    .layer(layer_id)
                    .is_some_and(|l| l.objects.iter().any(|o| &o.id == id)));
            if !in_layer {
                continue;
            }
        }
        if let Hit::Object(ref id) = item.hit
            && !slide.object(id).is_some_and(|(o, _)| o.locked)
            && coursecraft_render::item_hit_test_scaled(item, slide_pos, scale)
        {
            // A placeholder above this base object in the master's order
            // wins the click; layer/question items draw above the base
            // and keep theirs.
            if let Some((ph_index, ph_id, ph_rect)) = &placeholder_hit {
                let item_index = slide
                    .objects
                    .iter()
                    .position(|object| &object.id == id)
                    .unwrap_or(usize::MAX);
                if *ph_index > item_index {
                    return Some((ph_id.clone(), *ph_rect));
                }
            }
            return Some((id.clone(), item.rect));
        }
    }
    // No item took the click: a placeholder on the master being edited
    // composes to no draw item (the canvas draws its dashed hint
    // instead), so pick it by its frame here: in Master View it stays
    // selectable, movable and formattable.
    placeholder_hit.map(|(_, id, rect)| (id, rect))
}

/// The topmost unfilled master placeholder under `slide_pos` on the slide being
/// edited (never in Master View, never when the slide hides its master's
/// graphics). A placeholder is filled when the slide has an object with its id.
fn placeholder_hit(editor: &Editor, slide_pos: Pos2) -> Option<(&Object, PlaceholderKind, Rect)> {
    // Editing a slide layer: master placeholder hints are not click
    // targets there (a fill would strand `selection.object` on the base
    // layer while `selection.layer` stays set).
    if editor.ui.master_view
        || editor.selection.layer.is_some()
        || !slide_pos.x.is_finite()
        || !slide_pos.y.is_finite()
    {
        return None;
    }
    let slide = editor.session.course.play_slide(&editor.selection.slide)?;
    let claimed = editor
        .session
        .course
        .question_claimed_placeholder_ids(slide);
    for object in editor
        .session
        .course
        .slide_placeholders(slide)
        .into_iter()
        .filter(|o| !claimed.contains(&o.id))
        .rev()
    {
        let Some(kind) = object.placeholder else {
            continue;
        };
        if object.editor_hidden {
            continue;
        }
        let frame = object.frame;
        let rect = Rect::from_min_size(pos2(frame.x, frame.y), vec2(frame.w, frame.h));
        if frame.w.is_finite()
            && frame.h.is_finite()
            && rect.contains(slide_pos)
            && !slide.place_is_filled(&object.id)
        {
            return Some((object, kind, rect));
        }
    }
    None
}

pub(super) fn unfilled_placeholder_at(
    editor: &Editor,
    slide_pos: Pos2,
) -> Option<(String, PlaceholderKind)> {
    placeholder_hit(editor, slide_pos).map(|(object, kind, _)| (object.id.clone(), kind))
}

pub(super) fn unfilled_placeholder_border_at(
    editor: &Editor,
    slide_pos: Pos2,
    scale: f32,
) -> Option<(String, PlaceholderKind)> {
    let (object, kind, rect) = placeholder_hit(editor, slide_pos)?;
    let band_slide = (8.0 / scale.max(0.1)).clamp(4.0, 20.0);
    let band = (rect.width().min(rect.height()) * 0.25).min(band_slide);
    let offset = slide_pos - rect.min;
    (offset.x <= band
        || offset.y <= band
        || rect.max.x - slide_pos.x <= band
        || rect.max.y - slide_pos.y <= band)
        .then(|| (object.id.clone(), kind))
}

fn select_placeholder(editor: &mut Editor, id: String) {
    editor.selection.clear_objects();
    editor.ui.group_focus = None;
    editor.ui.timeline.cue_selected = None;
    editor.ui.timeline.slide_cue_selected = None;
    editor.ui.placeholder_slide = Some(editor.selection.slide.clone());
    editor.ui.selected_placeholder = Some(id);
}

/// Start filling a placeholder on `slide_id` by clicking its dashed hint:
/// text and title fill at once, picture and media open their file pickers, and
/// content opens its text-or-picture choice at `screen_pos`.
pub(super) fn start_placeholder_fill(
    editor: &mut Editor,
    slide_id: &str,
    placeholder: &str,
    kind: PlaceholderKind,
    screen_pos: Pos2,
) {
    match kind {
        PlaceholderKind::Text | PlaceholderKind::Title => {
            fill_text_placeholder_and_edit(editor, slide_id, placeholder);
        }
        PlaceholderKind::Picture => {
            editor.pending_image_pick = Some(PendingImagePick::PlaceholderFill {
                slide: slide_id.to_owned(),
                placeholder: placeholder.to_owned(),
                video: false,
            });
            editor.pending_requests.push(EditorRequest::PickImage);
        }
        PlaceholderKind::Media => {
            editor.pending_image_pick = Some(PendingImagePick::PlaceholderFill {
                slide: slide_id.to_owned(),
                placeholder: placeholder.to_owned(),
                video: true,
            });
            editor.pending_requests.push(EditorRequest::PickVideo);
        }
        PlaceholderKind::Content => {
            editor.ui.placeholder_choice = Some(crate::PlaceholderChoice {
                slide: slide_id.to_owned(),
                placeholder: placeholder.to_owned(),
                pos: screen_pos,
                pass: 0,
            });
        }
    }
}

/// The content placeholder menu's pick: text fills at once, picture opens the
/// picture picker (both through `slide.fill_placeholder`).
pub(super) fn start_placeholder_fill_choice(
    editor: &mut Editor,
    slide_id: &str,
    placeholder: &str,
    kind: PlaceholderKind,
) {
    match kind {
        PlaceholderKind::Picture => {
            editor.pending_image_pick = Some(PendingImagePick::PlaceholderFill {
                slide: slide_id.to_owned(),
                placeholder: placeholder.to_owned(),
                video: false,
            });
            editor.pending_requests.push(EditorRequest::PickImage);
        }
        _ => fill_text_placeholder_and_edit(editor, slide_id, placeholder),
    }
}

/// Fill a text placeholder with an empty text box and start typing in it, the way a
/// placeholder prompt works: the prompt's text is never put in the box, and leaving the
/// box empty puts the prompt back ([`settle_fresh_placeholder`], GitHub #34).
fn fill_text_placeholder_and_edit(editor: &mut Editor, slide_id: &str, placeholder: &str) {
    let Some(filled) = editor.run(
        "slide.fill_placeholder",
        serde_json::json!({
            "slide": slide_id,
            "placeholder": placeholder,
            "kind": { "type": "text", "text": "" },
        }),
    ) else {
        return;
    };
    // The new object's id is the place's id unless another object already has it.
    let id = filled
        .get("id")
        .and_then(serde_json::Value::as_str)
        .unwrap_or(placeholder)
        .to_owned();
    editor.selection.set_many([id.clone()]);
    editor.ui.fresh_placeholder = Some((
        slide_id.to_owned(),
        id.clone(),
        editor.session.undo_position(),
    ));
    editor.ui.fresh_placeholder_touched = false;
    super::inline_edit::start_inline_edit(editor, &id);
}

/// Whether the fresh placeholder's object is still blank text. Paragraph
/// formatting alone (an empty bullet, say) does not count as content.
fn fresh_object_is_blank(editor: &Editor, slide_id: &str, object_id: &str) -> bool {
    editor
        .session
        .course
        .slide(slide_id)
        .and_then(|slide| slide.object(object_id))
        .is_some_and(|(object, _)| {
            matches!(&object.kind, ObjectKind::Text { text, runs, .. } if text.trim().is_empty() && runs.iter().all(|r| r.text.trim().is_empty()))
        })
}

/// Discard the fresh placeholder's own undo steps: any formatting steps taken
/// on it after it was placed, then the placement step itself. `undo_len` is
/// the undo position right after placement, so this leaves no trace of the box.
fn discard_fresh_steps(editor: &mut Editor, undo_len: usize) -> bool {
    if editor.session.undo_position() < undo_len
        || editor.session.undo_position() - undo_len >= editor.session.undo_len()
    {
        return false;
    }
    while editor.session.undo_position() > undo_len {
        if editor.session.undo_discard().is_err() {
            return false;
        }
    }
    editor.session.undo_discard().is_ok()
}

/// Once typing in a click-filled placeholder ends: if it is still empty,
/// undo the fill (and any formatting steps taken on the box meanwhile) and
/// forget it, so the slide is as it was and the prompt shows.
pub(crate) fn settle_fresh_placeholder(editor: &mut Editor) {
    let Some((slide_id, object_id, undo_len)) = editor.ui.fresh_placeholder.clone() else {
        return;
    };
    if editor
        .ui
        .inline_edit
        .as_ref()
        .is_some_and(|edit| edit.object == object_id)
    {
        return;
    }
    editor.ui.fresh_placeholder = None;
    let touched = editor.ui.fresh_placeholder_touched;
    editor.ui.fresh_placeholder_touched = false;
    if !touched
        && fresh_object_is_blank(editor, &slide_id, &object_id)
        && discard_fresh_steps(editor, undo_len)
    {
        editor.selection.clear_objects();
    }
}

/// Before a command runs: a still-blank fresh text box is discarded first
/// when the command does not act on that box itself, so it is not left
/// behind on the old slide (New Slide, switching slides, and similar).
/// Commands that format the box itself may run; their steps are discarded
/// with the box when editing ends ([`settle_fresh_placeholder`]).
pub(crate) fn discard_blank_fresh_before_commands(
    editor: &mut Editor,
    steps: &[(String, serde_json::Value)],
) {
    let Some((slide_id, object_id, undo_len)) = editor.ui.fresh_placeholder.clone() else {
        return;
    };
    if !fresh_object_is_blank(editor, &slide_id, &object_id) {
        return;
    }
    if editor.ui.inline_edit.as_ref().is_some_and(|edit| {
        edit.slide == slide_id && edit.object == object_id && !edit.buffer.trim().is_empty()
    }) {
        return;
    }
    let targets_fresh = |params: &serde_json::Value| {
        let slide_ok = params
            .get("slide")
            .and_then(serde_json::Value::as_str)
            .is_none_or(|slide| slide == slide_id);
        slide_ok
            && (params.get("object").and_then(serde_json::Value::as_str)
                == Some(object_id.as_str())
                || params
                    .get("objects")
                    .and_then(serde_json::Value::as_array)
                    .is_some_and(|objects| {
                        objects.len() == 1
                            && objects
                                .first()
                                .and_then(serde_json::Value::as_str)
                                .is_some_and(|object| object == object_id)
                    }))
    };
    if steps
        .iter()
        .any(|(id, _)| matches!(id.as_str(), "edit.undo" | "edit.redo"))
    {
        return;
    }
    let mutating = |id: &str| {
        coursecraft_engine::registry()
            .iter()
            .any(|cmd| cmd.id == id && cmd.mutates)
    };
    let any_mutating = steps.iter().any(|(id, _)| mutating(id));
    let all_target_fresh = any_mutating
        && steps
            .iter()
            .all(|(id, params)| !mutating(id) || targets_fresh(params));
    if !any_mutating || all_target_fresh {
        // Work beyond text formatting done to the box itself (an
        // animation, say) keeps it: only a box that got nothing but
        // text or paragraph formatting is discarded while blank.
        if all_target_fresh
            && steps
                .iter()
                .any(|(id, _)| mutating(id) && !id.starts_with("text."))
        {
            editor.ui.fresh_placeholder_touched = true;
        }
        return;
    }
    if editor.ui.fresh_placeholder_touched {
        return;
    }
    if editor
        .ui
        .inline_edit
        .as_ref()
        .is_some_and(|edit| edit.slide == slide_id && edit.object == object_id)
    {
        editor.ui.inline_edit = None;
        editor.ui.inline_edit_measured_size = None;
        editor.ui.inline_edit_live_rect = None;
        editor.ui.inline_edit_ime_active = false;
        editor.ui.inline_edit_ime_before.clear();
        editor.ui.inline_edit_ime_cursor_before = None;
        editor.ui.inline_edit_ime_target = None;
    }
    editor.ui.fresh_placeholder = None;
    editor.ui.fresh_placeholder_touched = false;
    if discard_fresh_steps(editor, undo_len)
        && editor.selection.object.as_deref() == Some(object_id.as_str())
    {
        editor.selection.clear_objects();
    }
}

/// A table inner border near `start_pos` (screen), as `(object, column?, before, fractions)`.
pub(super) fn table_border_hit(
    editor: &Editor,
    t: &SlideTransform,
    start_pos: Pos2,
) -> Option<(String, bool, usize, Vec<f32>)> {
    if editor.selection.is_multi() {
        return None;
    }
    let object_id = editor.selection.object.clone()?;
    let slide = editor.session.course.slide(&editor.selection.slide)?;
    let (object, _) = slide.object(&object_id)?;
    let ObjectKind::Table { columns, rows, .. } = &object.kind else {
        return None;
    };
    let frame = Rect::from_min_size(
        pos2(object.frame.x, object.frame.y),
        vec2(object.frame.w, object.frame.h),
    );
    if !frame.is_positive() {
        return None;
    }
    let point = t.to_slide_pos(start_pos);
    if !point.x.is_finite() || !point.y.is_finite() || !frame.contains(point) {
        return None;
    }
    let scale = t.scale();
    let threshold = if scale.is_finite() && scale > 0.0 {
        6.0 / scale
    } else {
        6.0
    };
    let columns_offsets = coursecraft_course::table_fraction_offsets(columns);
    let mut best: Option<(f32, bool, usize, Vec<f32>)> = None;
    for boundary in 1..columns_offsets.len() {
        let Some((_, fraction)) = columns_offsets.get(boundary.saturating_sub(1)) else {
            continue;
        };
        let x = frame.left() + fraction * frame.width();
        let distance = (point.x - x).abs();
        if distance <= threshold && best.as_ref().is_none_or(|(d, _, _, _)| distance < *d) {
            best = Some((distance, true, boundary, columns.clone()));
        }
    }
    let heights: Vec<f32> = rows.iter().map(|row| row.height).collect();
    let row_offsets = coursecraft_course::table_fraction_offsets(&heights);
    for boundary in 1..row_offsets.len() {
        let Some((_, fraction)) = row_offsets.get(boundary.saturating_sub(1)) else {
            continue;
        };
        let y = frame.top() + fraction * frame.height();
        let distance = (point.y - y).abs();
        if distance <= threshold && best.as_ref().is_none_or(|(d, _, _, _)| distance < *d) {
            best = Some((distance, false, boundary, heights.clone()));
        }
    }
    best.map(|(_, column, before, fractions)| (object_id, column, before, fractions))
}

pub(super) fn handle_canvas_secondary_click(
    editor: &mut Editor,
    pos: Pos2,
    t: &SlideTransform,
    items: &[DrawItem],
    ppp: f32,
) {
    editor.ui.last_active_area = crate::ActiveArea::Canvas;
    editor.ui.context_placeholder = None;
    editor.ui.selected_placeholder = None;
    let inside = editor.ui.prefs.show_off_slide_objects || t.slide_rect().contains(pos);
    let slide_pos = t.to_slide_pos(pos);
    editor.ui.canvas_context_pos =
        (slide_pos.x.is_finite() && slide_pos.y.is_finite()).then_some(slide_pos);
    let picked = if inside && editor.ui.canvas_context_pos.is_some() {
        pick_object(
            &editor.session.course,
            &editor.selection,
            slide_pos,
            items,
            t.scale(),
            ppp,
        )
        .map(|(id, _)| id)
    } else {
        None
    };
    if let Some(session) = editor.editing_custom_state().cloned() {
        if inside && editor.ui.canvas_context_pos.is_some() {
            if let Some((extra_id, _, _)) = pick_state_extra(editor, slide_pos) {
                if let Some(active) = editor.ui.editing_state.as_mut() {
                    active.selected_extra = Some(extra_id);
                }
            } else if picked.as_deref() == Some(session.object_id.as_str())
                && let Some(active) = editor.ui.editing_state.as_mut()
            {
                active.selected_extra = None;
            }
        }
        return;
    }
    if let Some(id) = picked {
        if !editor.selection.contains(&id) {
            editor.select_object_group(&id);
        }
    } else if inside && let Some((id, _)) = unfilled_placeholder_at(editor, slide_pos) {
        editor.ui.context_placeholder = Some(id.clone());
        select_placeholder(editor, id);
    } else {
        editor.selection.clear_objects();
        editor.ui.group_focus = None;
    }
}

pub(super) fn show_canvas_context_menu(editor: &mut Editor, ui: &mut Ui, special_mode: bool) {
    if special_mode {
        crate::menu::show_canvas_special_menu(editor, ui);
    } else if editor
        .editing_custom_state()
        .is_some_and(|s| s.selected_extra.is_some())
    {
        crate::menu::show_state_extra_menu(editor, ui);
    } else if editor.selection.object.is_some() {
        crate::menu::show_object_row_menu(editor, ui);
    } else if editor.ui.context_placeholder.is_some() || editor.ui.selected_placeholder.is_some() {
        crate::menu::show_placeholder_menu(editor, ui);
    } else {
        crate::menu::show_canvas_background_menu(editor, ui);
    }
}

fn click_placeholder(editor: &mut Editor, slide_pos: Pos2, scale: f32, pos: Pos2) -> bool {
    if let Some((id, _)) = unfilled_placeholder_border_at(editor, slide_pos, scale) {
        select_placeholder(editor, id);
    } else if let Some((id, kind)) = unfilled_placeholder_at(editor, slide_pos) {
        let slide = editor.selection.slide.clone();
        start_placeholder_fill(editor, &slide, &id, kind, pos);
    } else {
        return false;
    }
    true
}

/// A click with the format painter armed: paint the picked object (its whole
/// group for an animation painter), or disarm a one-shot painter on empty canvas.
fn format_painter_click(editor: &mut Editor, picked: Option<String>) {
    if let Some(id) = picked {
        let targets = if editor.animation_painter_armed()
            && editor.ui.group_focus.is_none()
            && editor
                .selection
                .group_members(&editor.session.course, &id)
                .len()
                >= 2
            && let Some(gid) = editor
                .session
                .course
                .slide(&editor.selection.slide)
                .and_then(|s| s.object(&id))
                .and_then(|(o, _)| o.group.clone())
        {
            vec![gid]
        } else {
            editor.selection.group_members(&editor.session.course, &id)
        };
        editor.apply_format_painter(&targets);
    } else if editor
        .ui
        .format_painter
        .as_ref()
        .is_some_and(|fp| !fp.sticky)
    {
        editor.ui.format_painter = None;
    }
}

/// Select the table cell a click picked (or none). Shift+click in the selected
/// table's cells extends a range of cells from the anchor cell instead of
/// adding to the object selection: then it returns `true` and the click is done.
fn select_clicked_table_cell(
    editor: &mut Editor,
    picked: Option<&str>,
    slide_pos: Pos2,
    modifiers: egui::Modifiers,
) -> bool {
    let picked_cell = picked.and_then(|id| {
        editor
            .session
            .course
            .slide(&editor.selection.slide)
            .and_then(|slide| slide.object(id))
            .and_then(|(object, _)| table_cell_at_point(object, slide_pos))
    });
    if let (Some(id), Some(cell)) = (picked, picked_cell)
        && modifiers.shift
        && !modifiers.command
        && !editor.selection.is_multi()
        && editor.selection.object.as_deref() == Some(id)
        && editor.ui.table_cell.is_some()
    {
        editor.ui.table_cell_focus = (editor.ui.table_cell != Some(cell)).then_some(cell);
        return true;
    }
    editor.ui.set_table_cell(picked_cell);
    false
}

pub(super) fn handle_canvas_click(
    editor: &mut Editor,
    pos: Pos2,
    t: &SlideTransform,
    items: &[DrawItem],
    modifiers: egui::Modifiers,
    ppp: f32,
) {
    editor.ui.last_active_area = crate::ActiveArea::Canvas;
    editor.ui.selected_placeholder = None;
    editor.ui.context_placeholder = None;
    if let Some(session) = editor.editing_custom_state().cloned() {
        if editor.ui.prefs.show_off_slide_objects || t.slide_rect().contains(pos) {
            let slide_pos = t.to_slide_pos(pos);
            if let Some((extra_id, _, _)) = pick_state_extra(editor, slide_pos) {
                if let Some(active) = editor.ui.editing_state.as_mut() {
                    active.selected_extra = Some(extra_id);
                }
                return;
            }
            let picked = pick_object(
                &editor.session.course,
                &editor.selection,
                slide_pos,
                items,
                t.scale(),
                ppp,
            )
            .map(|(id, _)| id);
            if picked.as_deref() == Some(session.object_id.as_str())
                && let Some(active) = editor.ui.editing_state.as_mut()
            {
                active.selected_extra = None;
            }
        }
        return;
    }
    let additive = modifiers.shift || modifiers.command;
    if editor.ui.prefs.show_off_slide_objects || t.slide_rect().contains(pos) {
        let slide_pos = t.to_slide_pos(pos);
        if let Some(slide) = editor.session.course.slide(&editor.selection.slide)
            && let Some(ref q) = slide.question
            && q.kind == QuestionKind::Hotspot
        {
            for region in q.regions.iter().rev() {
                let r_rect =
                    Rect::from_min_size(pos2(region.x, region.y), vec2(region.w, region.h));
                if r_rect.contains(slide_pos) {
                    editor.ui.question.selected_region = Some(region.id.clone());
                    editor.selection.clear_objects();
                    return;
                }
            }
        }
        if !editor.is_editing_custom_state() {
            if let Some((key, _)) = super::question_items::hit(editor, items, slide_pos) {
                editor.ui.question.selected_item = Some(key);
                editor.selection.clear_objects();
                return;
            }
            editor.ui.question.selected_item = None;
        }
        let picked = pick_object(
            &editor.session.course,
            &editor.selection,
            slide_pos,
            items,
            t.scale(),
            ppp,
        )
        .map(|(id, _)| id);
        if let Some(session) = editor.editing_custom_state()
            && picked.as_deref() != Some(session.object_id.as_str())
        {
            return;
        }
        if picked.is_none()
            && editor.ui.format_painter.is_none()
            && !editor.is_editing_custom_state()
            && click_placeholder(editor, slide_pos, t.scale(), pos)
        {
            return;
        }
        if editor.ui.format_painter.is_some() {
            format_painter_click(editor, picked);
            return;
        }
        if select_clicked_table_cell(editor, picked.as_deref(), slide_pos, modifiers) {
            return;
        }
        if let Some(edit) = editor.ui.path_edit.as_ref()
            && picked.as_deref() != Some(edit.object.as_str())
        {
            editor.ui.path_edit = None;
        }
        match picked {
            Some(id) if additive => editor.toggle_object_group(&id),
            Some(id) if editor.selection.contains(&id) => {
                if editor.selection.is_multi() {
                    // A click without a drag on one object of a multi-selection
                    // narrows the selection to that object (or its group).
                    let members = editor.selection.group_members(&editor.session.course, &id);
                    let ids = editor.selection.ids();
                    let same = members.len() == ids.len()
                        && ids.iter().all(|other| members.contains(other));
                    if !same {
                        editor.select_object_group(&id);
                        return;
                    }
                }
                if editor.ui.group_focus.as_deref() != Some(id.as_str()) {
                    editor.ui.group_focus = None;
                }
            }
            Some(id) => editor.select_object_group(&id),
            None if !additive => {
                editor.selection.clear_objects();
                editor.ui.group_focus = None;
            }
            None => {}
        }
    } else if editor.ui.format_painter.is_some() {
        if editor
            .ui
            .format_painter
            .as_ref()
            .is_some_and(|fp| !fp.sticky)
        {
            editor.ui.format_painter = None;
        }
    } else if !additive {
        editor.selection.clear_objects();
        editor.ui.group_focus = None;
        editor.ui.path_edit = None;
    }
}

pub(super) fn handle_canvas_double_click(
    editor: &mut Editor,
    pos: Pos2,
    t: &SlideTransform,
    items: &[DrawItem],
    modifiers: egui::Modifiers,
    ppp: f32,
) {
    if editor.ui.prefs.show_off_slide_objects || t.slide_rect().contains(pos) {
        let slide_pos = t.to_slide_pos(pos);
        if let Some(session) = editor.editing_custom_state().cloned()
            && let Some((extra_id, _, _)) = pick_state_extra(editor, slide_pos)
        {
            if let Some(active) = editor.ui.editing_state.as_mut() {
                active.selected_extra = Some(extra_id.clone());
            }
            start_extra_inline_edit(
                editor,
                &session.slide_id,
                &session.object_id,
                &session.state_name,
                &extra_id,
            );
            return;
        }
        let picked = pick_object(
            &editor.session.course,
            &editor.selection,
            slide_pos,
            items,
            t.scale(),
            ppp,
        )
        .map(|(id, _)| id);
        if let Some(session) = editor.editing_custom_state()
            && picked.as_deref() != Some(session.object_id.as_str())
        {
            return;
        }
        if let Some(id) = picked {
            let group_size = editor
                .selection
                .group_members(&editor.session.course, &id)
                .len();
            let in_group = group_size > 1;
            let in_selection = editor.selection.contains(&id);
            let focused = editor.ui.group_focus.as_deref() == Some(id.as_str());
            if in_group && in_selection && !focused {
                editor.selection.set_many([id.clone()]);
                editor.ui.group_focus = Some(id);
                return;
            }
            let editing_path = editor
                .ui
                .path_edit
                .as_ref()
                .is_some_and(|edit| edit.object == id);
            if editing_path {
                if path_edit_double_click(editor, &id, slide_pos, t) {
                    return;
                }
                editor.ui.path_edit = None;
            }
            let kind = editor
                .session
                .course
                .slide(&editor.selection.slide)
                .and_then(|slide| slide.object(&id))
                .map(|(object, _)| object.kind.clone());
            if matches!(kind, Some(ObjectKind::Path { .. })) {
                start_path_edit(editor, &id);
                return;
            }
            match kind {
                Some(
                    coursecraft_course::ObjectKind::Text { .. }
                    | coursecraft_course::ObjectKind::Button { .. },
                ) => {
                    start_inline_edit(editor, &id);
                    return;
                }
                Some(coursecraft_course::ObjectKind::Shape { shape, .. })
                    if coursecraft_course::shape_allows_text(shape) =>
                {
                    start_inline_edit(editor, &id);
                    return;
                }
                Some(coursecraft_course::ObjectKind::Table { .. }) => {
                    let cell = editor
                        .session
                        .course
                        .slide(&editor.selection.slide)
                        .and_then(|slide| slide.object(&id))
                        .and_then(|(object, _)| table_cell_at_point(object, slide_pos));
                    if let Some((row, column)) = cell {
                        start_table_cell_edit(editor, &id, row, column);
                    }
                    return;
                }
                Some(coursecraft_course::ObjectKind::Image { .. }) if editor.start_crop(&id) => {
                    // Crop mode opened; a placeholder (missing file) falls
                    // through and stays a plain selection.
                    return;
                }
                _ => {}
            }
        }
    }
    handle_canvas_click(editor, pos, t, items, modifiers, ppp);
}
