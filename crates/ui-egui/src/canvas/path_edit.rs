//! Path point editing and draw tools for the canvas.

use super::drag_handles::{PLACEMENT_CLICK_SLOP, finite_pos};
use super::hit_test::{world_to_extra_frame, world_to_extra_rotation};
use crate::{DrawTool, Editor, PlacementTool};
use coursecraft_course::{
    ConnectorStyle, Glue, LineEnd, Object, ObjectKind, Path, PathStyle, Point,
};
use coursecraft_render::SlideTransform;
use egui::{Pos2, Rect, Ui, pos2, vec2};

/// Active freehand/line/connector drawing gesture.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawSession {
    pub tool: DrawTool,
    /// Committed points in slide coordinates. Drag tools keep the current end here.
    pub points: Vec<Pos2>,
    /// Press position for the current gesture.
    pub press: Option<Pos2>,
    pub dragging: bool,
    pub moved: bool,
    /// Target the connector's start end snapped to when the gesture began.
    pub start_glue: Option<Glue>,
}

/// Point-editing mode for one path object.
#[derive(Debug, Clone, PartialEq)]
pub struct PathEdit {
    pub slide: String,
    pub object: String,
    pub selected_point: Option<usize>,
}

impl PathEdit {
    #[must_use]
    pub fn new(slide: impl Into<String>, object: impl Into<String>) -> Self {
        Self {
            slide: slide.into(),
            object: object.into(),
            selected_point: None,
        }
    }
}

/// Whether `path`'s points can be directly dragged in point-edit mode.
#[must_use]
pub fn path_points_editable(path: &coursecraft_course::Path) -> bool {
    path.style != PathStyle::Bezier
}

/// Enter point editing for a path object. A path whose points are not editable is
/// only selected.
pub fn start_path_edit(editor: &mut Editor, object_id: &str) {
    editor.selection.set_many([object_id.to_owned()]);
    let editable = editor
        .session
        .course
        .slide(&editor.selection.slide)
        .and_then(|slide| slide.object(object_id))
        .is_some_and(|(object, _)| {
            matches!(&object.kind, ObjectKind::Path { path } if path_points_editable(path))
        });
    if !editable {
        editor.ui.path_edit = None;
        return;
    }
    editor.ui.path_edit = Some(PathEdit::new(
        editor.selection.slide.clone(),
        object_id.to_owned(),
    ));
}

/// Commit normalized path points through `object.set_path`, using `frame`.
fn commit_path_points(
    editor: &mut Editor,
    object_id: &str,
    frame: Rect,
    points: &[coursecraft_course::PathPoint],
) {
    let slide_points: Vec<Point> = points
        .iter()
        .map(|point| Point {
            x: frame.min.x + point.x * frame.width(),
            y: frame.min.y + point.y * frame.height(),
        })
        .collect();
    if slide_points.len() < coursecraft_course::PATH_MIN_POINTS
        || slide_points
            .iter()
            .any(|point| !point.x.is_finite() || !point.y.is_finite())
    {
        return;
    }
    editor.run(
        "object.set_path",
        serde_json::json!({
            "slide": editor.selection.slide,
            "object": object_id,
            "points": slide_points,
        }),
    );
}

/// Where a point clicked on segment `segment` of the drawn line `flat` goes among the path's
/// own `points`: after every point the line has passed by then. A curve is drawn with many
/// short segments between two of its points.
fn insert_index(
    points: &[coursecraft_render::ShapePoint],
    flat: &[coursecraft_render::ShapePoint],
    segment: usize,
) -> usize {
    let mut passed = 0usize;
    for at in flat.iter().take(segment.saturating_add(1)) {
        while points
            .get(passed)
            .is_some_and(|p| (p.0 - at.0).abs() < 0.01 && (p.1 - at.1).abs() < 0.01)
        {
            passed += 1;
        }
    }
    passed.max(1)
}

/// Add or remove a point on the selected path from a double-click.
pub(super) fn path_edit_double_click(
    editor: &mut Editor,
    object_id: &str,
    slide_pos: Pos2,
    t: &SlideTransform,
) -> bool {
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return false;
    };
    let Some((object, _)) = slide.object(object_id) else {
        return false;
    };
    let ObjectKind::Path { path } = &object.kind else {
        return false;
    };
    let frame = Rect::from_min_size(
        pos2(object.frame.x, object.frame.y),
        vec2(object.frame.w.max(1.0), object.frame.h.max(1.0)),
    );
    let screen = t.to_screen_pos(slide_pos);
    for (index, point) in path.points.iter().enumerate() {
        let centre = t.to_screen_pos(pos2(
            frame.min.x + point.x * frame.width(),
            frame.min.y + point.y * frame.height(),
        ));
        if Rect::from_center_size(centre, vec2(12.0, 12.0)).contains(screen) {
            if path.points.len() <= coursecraft_course::PATH_MIN_POINTS {
                return true;
            }
            let mut points = path.points.clone();
            points.remove(index);
            if let Some(edit) = editor.ui.path_edit.as_mut() {
                edit.selected_point = None;
            }
            commit_path_points(editor, object_id, frame, &points);
            return true;
        }
    }

    let slide_points: Vec<coursecraft_render::ShapePoint> = path
        .points
        .iter()
        .map(|point| {
            (
                frame.min.x + point.x * frame.width(),
                frame.min.y + point.y * frame.height(),
            )
        })
        .collect();
    let flat =
        coursecraft_render::flatten_path(&slide_points, path.style, path.connector, path.closed);
    let Some((segment, _, distance)) =
        coursecraft_render::path_closest(&flat, (slide_pos.x, slide_pos.y))
    else {
        return false;
    };
    let scale = t.scale();
    let threshold = if scale.is_finite() && scale > 0.0 {
        6.0 / scale
    } else {
        6.0
    };
    if !distance.is_finite() || distance > threshold {
        return false;
    }
    if path.points.len() >= coursecraft_course::PATH_MAX_POINTS {
        return true;
    }
    let mut points = path.points.clone();
    let inserted = coursecraft_course::PathPoint {
        x: ((slide_pos.x - frame.min.x) / frame.width()).clamp(0.0, 1.0),
        y: ((slide_pos.y - frame.min.y) / frame.height()).clamp(0.0, 1.0),
    };
    let index = insert_index(&slide_points, &flat, segment).min(points.len());
    points.insert(index, inserted);
    if let Some(edit) = editor.ui.path_edit.as_mut() {
        edit.selected_point = Some(index);
    }
    commit_path_points(editor, object_id, frame, &points);
    true
}

/// Delete the selected point of the active path edit, if it would leave two.
#[must_use]
pub fn delete_selected_path_point(editor: &mut Editor) -> bool {
    let Some(edit) = editor.ui.path_edit.clone() else {
        return false;
    };
    if editor.selection.object.as_deref() != Some(edit.object.as_str()) {
        editor.ui.path_edit = None;
        return false;
    }
    let Some(index) = edit.selected_point else {
        return false;
    };
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return false;
    };
    let Some((object, _)) = slide.object(&edit.object) else {
        return false;
    };
    let ObjectKind::Path { path } = &object.kind else {
        return false;
    };
    if path.points.len() <= coursecraft_course::PATH_MIN_POINTS || index >= path.points.len() {
        return true;
    }
    let frame = Rect::from_min_size(
        pos2(object.frame.x, object.frame.y),
        vec2(object.frame.w.max(1.0), object.frame.h.max(1.0)),
    );
    let mut points = path.points.clone();
    points.remove(index);
    if let Some(edit) = editor.ui.path_edit.as_mut() {
        edit.selected_point = None;
    }
    commit_path_points(editor, &edit.object, frame, &points);
    true
}

/// A fresh default name for a drawn path, `Line 1` style.
fn next_draw_name(editor: &Editor, base: &str) -> String {
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return base.to_owned();
    };
    for n in 1..=10_000u32 {
        let candidate = format!("{base} {n}");
        let taken = slide
            .objects
            .iter()
            .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter()))
            .any(|object| object.name == candidate);
        if !taken {
            return candidate;
        }
    }
    base.to_owned()
}

/// Snap a drag end to 45° steps around `start`.
pub(super) fn snap_45(start: Pos2, end: Pos2) -> Pos2 {
    let delta = end - start;
    let len = delta.length();
    if !len.is_finite() || len <= 0.0 {
        return end;
    }
    let step = std::f32::consts::FRAC_PI_4;
    let angle = (delta.y.atan2(delta.x) / step).round() * step;
    pos2(start.x + len * angle.cos(), start.y + len * angle.sin())
}

fn distance_to_segment(point: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    if !len2.is_finite() || len2 <= 1e-8 {
        return (point - a).length();
    }
    let t = ((point - a).dot(ab) / len2).clamp(0.0, 1.0);
    (point - (a + ab * t)).length()
}

/// Ramer-Douglas-Peucker simplification, iterative so hostile point counts
/// cannot exhaust the stack.
fn simplify_rdp(points: &[Pos2], epsilon: f32) -> Vec<Pos2> {
    let count = points.len();
    if count <= 2 || !epsilon.is_finite() || epsilon <= 0.0 {
        return points.to_vec();
    }
    let mut keep = vec![false; count];
    if let Some(first) = keep.first_mut() {
        *first = true;
    }
    if let Some(last) = keep.last_mut() {
        *last = true;
    }
    let mut stack: Vec<(usize, usize)> = vec![(0, count.saturating_sub(1))];
    let mut guard = 0usize;
    while let Some((start, end)) = stack.pop() {
        guard = guard.saturating_add(1);
        if guard > count.saturating_mul(4).saturating_add(64) || end <= start + 1 {
            continue;
        }
        let (Some(&a), Some(&b)) = (points.get(start), points.get(end)) else {
            continue;
        };
        let mut farthest = None;
        let mut farthest_d = 0.0f32;
        for (index, &point) in points.iter().enumerate().take(end).skip(start + 1) {
            let d = distance_to_segment(point, a, b);
            if d > farthest_d {
                farthest_d = d;
                farthest = Some(index);
            }
        }
        if farthest_d > epsilon
            && let Some(index) = farthest
            && let Some(slot) = keep.get_mut(index)
        {
            *slot = true;
            stack.push((start, index));
            stack.push((index, end));
        }
    }
    points
        .iter()
        .enumerate()
        .filter(|(index, _)| keep.get(*index).copied().unwrap_or(false))
        .map(|(_, point)| *point)
        .collect()
}

/// Keep at most `max` points, preserving the first and last.
fn cap_points(points: &[Pos2], max: usize) -> Vec<Pos2> {
    if points.len() <= max || max < 2 {
        return points.to_vec();
    }
    let last = points.len().saturating_sub(1);
    (0..max)
        .filter_map(|i| {
            let index = if max == 1 {
                0
            } else {
                i.saturating_mul(last) / (max - 1)
            };
            points.get(index).copied()
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct ConnectorSnap {
    pub(super) glue: Glue,
    pub(super) point: Pos2,
}

pub(super) fn is_connector(object: &Object) -> bool {
    matches!(&object.kind, ObjectKind::Path { path } if path.connector.is_some())
}

/// The four connection sites of a frame, in slide coordinates.
pub(super) fn connector_sites(frame: coursecraft_course::Rect) -> [Pos2; 4] {
    [
        pos2(frame.x + frame.w * 0.5, frame.y),
        pos2(frame.x + frame.w, frame.y + frame.h * 0.5),
        pos2(frame.x + frame.w * 0.5, frame.y + frame.h),
        pos2(frame.x, frame.y + frame.h * 0.5),
    ]
}

fn same_owner_objects(editor: &Editor) -> Vec<&Object> {
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return Vec::new();
    };
    match editor.selection.layer.as_deref() {
        Some(layer) => slide
            .layer(layer)
            .map(|layer| layer.objects.iter().collect())
            .unwrap_or_default(),
        None => slide.objects.iter().collect(),
    }
}

/// Snap the pointer to the nearest site dot within 12 screen px, ignoring
/// connectors and the object being edited. `Alt` disables snapping.
pub(super) fn connector_snap(
    editor: &Editor,
    t: &SlideTransform,
    pointer: Pos2,
    exclude: Option<&str>,
    alt: bool,
) -> Option<ConnectorSnap> {
    if alt {
        return None;
    }
    let mut best: Option<(f32, ConnectorSnap)> = None;
    for object in same_owner_objects(editor) {
        if exclude == Some(object.id.as_str()) || is_connector(object) {
            continue;
        }
        for (site, point) in connector_sites(object.frame).into_iter().enumerate() {
            let screen = t.to_screen_pos(point);
            let distance = (screen - pointer).length();
            if distance.is_finite()
                && distance <= 12.0
                && best.as_ref().is_none_or(|(best, _)| distance < *best)
            {
                #[allow(clippy::cast_possible_truncation)]
                let site = site as u8;
                best = Some((
                    distance,
                    ConnectorSnap {
                        glue: Glue {
                            object: object.id.clone(),
                            site,
                        },
                        point,
                    },
                ));
            }
        }
    }
    best.map(|(_, snap)| snap)
}

/// The object whose four site dots should show: the nearest snap target, else
/// the topmost object under or near the pointer in the same owner.
pub(super) fn connector_site_target(
    editor: &Editor,
    t: &SlideTransform,
    pointer: Pos2,
    exclude: Option<&str>,
) -> Option<(String, coursecraft_course::Rect)> {
    let objects = same_owner_objects(editor);
    let snap = connector_snap(editor, t, pointer, exclude, false);
    if let Some(snap) = snap
        && let Some(object) = objects.iter().find(|object| object.id == snap.glue.object)
    {
        return Some((object.id.clone(), object.frame));
    }
    let near = 24.0;
    objects
        .iter()
        .rev()
        .filter(|object| exclude != Some(object.id.as_str()) && !is_connector(object))
        .find(|object| {
            let frame = coursecraft_course::Rect {
                x: object.frame.x,
                y: object.frame.y,
                w: object.frame.w.max(1.0),
                h: object.frame.h.max(1.0),
            };
            t.to_screen_rect(Rect::from_min_size(
                pos2(frame.x, frame.y),
                vec2(frame.w, frame.h),
            ))
            .expand(near)
            .contains(pointer)
        })
        .map(|object| (object.id.clone(), object.frame))
}

fn fresh_path_id(editor: &Editor) -> String {
    let slide = editor.session.course.slide(&editor.selection.slide);
    (1u64..)
        .map(|n| format!("path{n}"))
        .find(|candidate| slide.is_none_or(|slide| !slide.local_ids().any(|id| id == candidate)))
        .unwrap_or_else(|| "path".to_owned())
}

/// Commit a drawn path through one `object.add` command.
fn commit_draw(
    editor: &mut Editor,
    tool: DrawTool,
    points: &[Pos2],
    closed: bool,
    start_glue: Option<Glue>,
    end_glue: Option<Glue>,
) {
    let mut points: Vec<Pos2> = points
        .iter()
        .copied()
        .filter(|point| point.x.is_finite() && point.y.is_finite())
        .collect();
    points = cap_points(&points, coursecraft_course::PATH_MAX_POINTS);
    let is_hotspot_freeform = matches!(
        editor.ui.placement_tool,
        Some(PlacementTool::Hotspot(
            coursecraft_course::HotspotObjectShape::Freeform
        ))
    );
    let min_points = if is_hotspot_freeform {
        3
    } else {
        coursecraft_course::PATH_MIN_POINTS
    };
    if points.len() < min_points {
        return;
    }
    let slide_points: Vec<Point> = points
        .iter()
        .map(|point| Point {
            x: point.x,
            y: point.y,
        })
        .collect();
    let Some((frame, fractions)) = coursecraft_course::path_frame_and_points(&slide_points) else {
        return;
    };
    if is_hotspot_freeform {
        commit_hotspot_freeform(editor, frame, fractions);
        return;
    }
    let theme = &editor.session.course.theme;
    let style = if tool == DrawTool::Curve {
        PathStyle::Curved
    } else {
        PathStyle::Straight
    };
    let connector = match tool {
        DrawTool::ElbowConnector => Some(ConnectorStyle::Elbow),
        DrawTool::CurvedConnector => Some(ConnectorStyle::Curved),
        DrawTool::Line
        | DrawTool::Arrow
        | DrawTool::Curve
        | DrawTool::Freeform
        | DrawTool::Scribble
        | DrawTool::MotionPath => None,
    };
    let wants_glue = connector.is_some() && (start_glue.is_some() || end_glue.is_some());
    let path = Path {
        points: fractions,
        style,
        closed,
        subpaths: Vec::new(),
        fill: closed.then(|| theme.accent.clone()),
        fill_style: None,
        outline: coursecraft_course::Outline {
            color: theme.text.clone(),
            width: 2.0,
            dash: coursecraft_course::DashStyle::Solid,
            dash_pattern: None,
            join: coursecraft_course::LineJoin::Miter,
            miter_limit: None,
            cap: Default::default(),
            gradient: None,
        },
        start_end: LineEnd::None,
        end_end: if tool == DrawTool::Arrow {
            LineEnd::Arrow
        } else {
            LineEnd::None
        },
        connector,
        start_glue: start_glue.clone(),
        end_glue: end_glue.clone(),
        text: None,
    };
    let name = next_draw_name(editor, tool.base_name());
    if let Some(session) = editor.editing_custom_state().cloned() {
        let world_rect = Rect::from_min_size(pos2(frame.x, frame.y), vec2(frame.w, frame.h));
        let Some((extra_frame, extra_rot)) = editor
            .session
            .course
            .slide(&session.slide_id)
            .and_then(|s| s.object(&session.object_id))
            .map(|(parent, _)| {
                (
                    world_to_extra_frame(parent, &session.state_name, world_rect),
                    world_to_extra_rotation(parent, &session.state_name, 0.0),
                )
            })
        else {
            editor.ui.placement_tool = None;
            editor.ui.draw = None;
            return;
        };
        let mut extra_path = path;
        extra_path.connector = None;
        extra_path.start_glue = None;
        extra_path.end_glue = None;
        let Ok(path_json) = serde_json::to_value(&extra_path) else {
            editor.ui.placement_tool = None;
            editor.ui.draw = None;
            return;
        };
        let mut kind_json = path_json;
        if let Some(obj) = kind_json.as_object_mut() {
            obj.insert("type".to_owned(), serde_json::json!("path"));
        }
        let result = editor.run(
            "object.state_add_extra",
            serde_json::json!({
                "slide": session.slide_id,
                "object": session.object_id,
                "state": session.state_name,
                "extra": {
                    "name": name,
                    "kind": kind_json,
                    "frame": extra_frame,
                    "rotation": extra_rot,
                }
            }),
        );
        editor.ui.placement_tool = None;
        editor.ui.draw = None;
        if let Some(id) = result
            .as_ref()
            .and_then(|value| value.get("id"))
            .and_then(serde_json::Value::as_str)
            && let Some(active) = editor.ui.editing_state.as_mut()
        {
            active.selected_extra = Some(id.to_owned());
        }
        return;
    }
    if wants_glue {
        // Add first, then attach both ends through `object.set_path` in the same
        // batch, so the placement is one undo step.
        let id = fresh_path_id(editor);
        let mut plain = path.clone();
        plain.start_glue = None;
        plain.end_glue = None;
        let kind = ObjectKind::Path { path: plain };
        let Ok(kind_json) = serde_json::to_value(&kind) else {
            return;
        };
        let mut add = serde_json::json!({
            "slide": editor.selection.slide,
            "id": id,
            "kind": kind_json,
            "frame": {
                "x": frame.x,
                "y": frame.y,
                "w": frame.w,
                "h": frame.h,
            },
            "name": name,
        });
        if let Some(ref lid) = editor.selection.layer {
            add["layer"] = serde_json::json!(lid);
        }
        let attach = serde_json::json!({
            "slide": editor.selection.slide,
            "object": id,
            "points": slide_points,
            "start_glue": start_glue,
            "end_glue": end_glue,
        });
        let steps = vec![
            ("object.add".to_owned(), add),
            ("object.set_path".to_owned(), attach),
        ];
        let placed = editor.run_batch(&steps).is_some();
        editor.ui.placement_tool = None;
        editor.ui.draw = None;
        if placed {
            editor.select_object_group(&id);
        }
        return;
    }

    let kind = ObjectKind::Path { path };
    let Ok(kind_json) = serde_json::to_value(&kind) else {
        return;
    };
    let mut params = serde_json::json!({
        "slide": editor.selection.slide,
        "kind": kind_json,
        "frame": {
            "x": frame.x,
            "y": frame.y,
            "w": frame.w,
            "h": frame.h,
        },
        "name": name,
    });
    if let Some(ref lid) = editor.selection.layer {
        params["layer"] = serde_json::json!(lid);
    }
    let result = editor.run("object.add", params);
    editor.ui.placement_tool = None;
    editor.ui.draw = None;
    if let Some(id) = result
        .as_ref()
        .and_then(|value| value.get("id"))
        .and_then(serde_json::Value::as_str)
    {
        editor.select_object_group(id);
    }
}

/// Commit a freeform hotspot polygon via `object.add`.
fn commit_hotspot_freeform(
    editor: &mut Editor,
    frame: coursecraft_course::Rect,
    points: Vec<coursecraft_course::PathPoint>,
) {
    if points.len() < 3 {
        return;
    }
    let kind = ObjectKind::Hotspot {
        shape: coursecraft_course::HotspotObjectShape::Freeform,
        points,
        label: String::new(),
    };
    let Ok(kind_json) = serde_json::to_value(&kind) else {
        editor.ui.placement_tool = None;
        editor.ui.draw = None;
        return;
    };
    let name = crate::toolbar::next_object_name(editor, "Hotspot");
    let mut params = serde_json::json!({
        "slide": editor.selection.slide,
        "kind": kind_json,
        "frame": {
            "x": frame.x,
            "y": frame.y,
            "w": frame.w,
            "h": frame.h,
        },
        "name": name,
    });
    if let Some(ref lid) = editor.selection.layer {
        params["layer"] = serde_json::json!(lid);
    }
    let result = editor.run("object.add", params);
    editor.ui.placement_tool = None;
    editor.ui.draw = None;
    if let Some(id) = result
        .as_ref()
        .and_then(|value| value.get("id"))
        .and_then(serde_json::Value::as_str)
    {
        editor.select_object_group(id);
    }
}

/// Finish a curve, freeform or scribble session.
pub(super) fn finish_draw_session(editor: &mut Editor, closed: bool) {
    let Some(session) = editor.ui.draw.clone() else {
        return;
    };
    let min_points = if matches!(
        editor.ui.placement_tool,
        Some(PlacementTool::Hotspot(
            coursecraft_course::HotspotObjectShape::Freeform
        ))
    ) {
        3
    } else {
        coursecraft_course::PATH_MIN_POINTS
    };
    if session.points.len() < min_points {
        editor.ui.draw = None;
        return;
    }
    commit_draw(editor, session.tool, &session.points, closed, None, None);
}

/// Read and apply input for an armed draw tool.
#[allow(clippy::cognitive_complexity)]
pub(super) fn process_draw_tool(
    editor: &mut Editor,
    t: &SlideTransform,
    ui: &Ui,
    response: &egui::Response,
) {
    let is_hotspot_freeform = matches!(
        editor.ui.placement_tool,
        Some(PlacementTool::Hotspot(
            coursecraft_course::HotspotObjectShape::Freeform
        ))
    );
    let tool = match editor.ui.placement_tool.clone() {
        Some(PlacementTool::Draw(tool)) => tool,
        Some(PlacementTool::Hotspot(coursecraft_course::HotspotObjectShape::Freeform)) => {
            DrawTool::Freeform
        }
        _ => return,
    };
    if tool == DrawTool::MotionPath {
        super::motion_draw::process(editor, t, ui);
        return;
    }
    let min_points = if is_hotspot_freeform {
        3
    } else {
        coursecraft_course::PATH_MIN_POINTS
    };
    let pointer = ui.input(|i| i.pointer.interact_pos());
    let slide_pos = pointer.map(|pos| t.to_slide_pos(pos));
    let inside = pointer
        .is_some_and(|pos| editor.ui.prefs.show_off_slide_objects || t.slide_rect().contains(pos));
    let primary_pressed = ui.input(|i| i.pointer.primary_pressed());
    let primary_released = ui.input(|i| i.pointer.primary_released());
    let primary_down = ui.input(|i| i.pointer.primary_down());
    let shift = ui.input(|i| i.modifiers.shift);
    let alt = ui.input(|i| i.modifiers.alt);
    let is_connector_tool = matches!(tool, DrawTool::ElbowConnector | DrawTool::CurvedConnector);
    let double = ui.input(|i| {
        i.pointer
            .button_double_clicked(egui::PointerButton::Primary)
            || i.pointer
                .button_triple_clicked(egui::PointerButton::Primary)
    });
    let scale = t.scale();
    let close_radius = if scale.is_finite() && scale > 0.0 {
        8.0 / scale
    } else {
        8.0
    };

    if tool.is_drag() {
        if primary_pressed
            && inside
            && let Some(raw_start) = slide_pos
            && finite_pos(raw_start)
        {
            let snap = if is_connector_tool {
                pointer.and_then(|pointer| connector_snap(editor, t, pointer, None, alt))
            } else {
                None
            };
            let start = snap.as_ref().map_or(raw_start, |snap| snap.point);
            editor.ui.draw = Some(DrawSession {
                tool,
                points: vec![start, start],
                press: Some(start),
                dragging: true,
                moved: false,
                start_glue: snap.map(|snap| snap.glue),
            });
        }
        let Some(mut session) = editor.ui.draw.clone() else {
            return;
        };
        if session.tool != tool {
            editor.ui.draw = None;
            return;
        }
        let Some(start) = session.press else {
            editor.ui.draw = None;
            return;
        };
        if let Some(current) = slide_pos
            && finite_pos(current)
            && let Some(slot) = session.points.get_mut(1)
        {
            *slot = current;
            session.moved = (current - start).length() >= PLACEMENT_CLICK_SLOP;
        }
        if primary_released || !primary_down {
            let raw_end = slide_pos
                .filter(|pos| finite_pos(*pos))
                .or_else(|| session.points.get(1).copied())
                .unwrap_or(start);
            let end_snap = if is_connector_tool {
                pointer.and_then(|pointer| connector_snap(editor, t, pointer, None, alt))
            } else {
                None
            };
            let moved = session.moved
                || ((raw_end - start).length() >= PLACEMENT_CLICK_SLOP
                    && (raw_end - start).length().is_finite());
            let end = if let Some(snap) = &end_snap {
                snap.point
            } else if moved && shift {
                snap_45(start, raw_end)
            } else if !moved {
                pos2(start.x + 160.0, start.y)
            } else {
                raw_end
            };
            if (end - start).length() > 1e-4 {
                commit_draw(
                    editor,
                    tool,
                    &[start, end],
                    false,
                    session.start_glue.clone(),
                    end_snap.map(|snap| snap.glue),
                );
            } else {
                editor.ui.draw = None;
                editor.ui.placement_tool = None;
            }
        } else {
            editor.ui.draw = Some(session);
            ui.ctx().request_repaint();
        }
        return;
    }

    if tool == DrawTool::Scribble {
        if primary_pressed
            && inside
            && let Some(start) = slide_pos
            && finite_pos(start)
        {
            editor.ui.draw = Some(DrawSession {
                tool,
                points: vec![start],
                press: Some(start),
                dragging: true,
                moved: false,
                start_glue: None,
            });
        }
        let Some(mut session) = editor.ui.draw.clone() else {
            return;
        };
        if session.tool != tool {
            editor.ui.draw = None;
            return;
        }
        if let (Some(current), true) = (slide_pos, session.dragging)
            && finite_pos(current)
            && session
                .points
                .last()
                .is_none_or(|last| (*last - current).length() >= 1.0)
            && session.points.len() < coursecraft_course::PATH_MAX_POINTS.saturating_mul(2)
        {
            session.points.push(current);
            session.moved = true;
        }
        if primary_released || !primary_down {
            editor.ui.draw = None;
            editor.ui.placement_tool = None;
            let simplified = simplify_rdp(&session.points, 1.5);
            let simplified = cap_points(&simplified, coursecraft_course::PATH_MAX_POINTS);
            if simplified.len() >= coursecraft_course::PATH_MIN_POINTS {
                commit_draw(editor, tool, &simplified, false, None, None);
            }
        } else {
            editor.ui.draw = Some(session);
            ui.ctx().request_repaint();
        }
        return;
    }

    // Curve and Freeform: click to add points, with a freehand drag for Freeform.
    let wants_keyboard = ui.ctx().egui_wants_keyboard_input();
    if !wants_keyboard && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
        finish_draw_session(editor, false);
        return;
    }
    if !wants_keyboard
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace))
        && let Some(session) = editor.ui.draw.as_mut()
    {
        session.points.pop();
        session.moved = false;
        return;
    }

    if primary_pressed && inside {
        let Some(point) = slide_pos else {
            return;
        };
        if !finite_pos(point) {
            return;
        }
        match editor.ui.draw.as_mut() {
            Some(session) if session.tool == tool => {
                session.press = Some(point);
                session.dragging = true;
                session.moved = false;
                let near_first = session
                    .points
                    .first()
                    .is_some_and(|first| (*first - point).length() <= close_radius);
                if tool == DrawTool::Freeform
                    && !(is_hotspot_freeform && near_first)
                    && session
                        .points
                        .last()
                        .is_none_or(|last| (*last - point).length() >= 1.0)
                {
                    session.points.push(point);
                }
            }
            _ => {
                let mut points = Vec::new();
                if tool == DrawTool::Freeform {
                    points.push(point);
                }
                editor.ui.draw = Some(DrawSession {
                    tool,
                    points,
                    press: Some(point),
                    dragging: true,
                    moved: false,
                    start_glue: None,
                });
            }
        }
        ui.ctx().request_repaint();
    }

    if let (Some(session), Some(current)) = (editor.ui.draw.as_mut(), slide_pos)
        && session.dragging
        && primary_down
        && !primary_pressed
        && !primary_released
        && tool == DrawTool::Freeform
        && finite_pos(current)
        && !(is_hotspot_freeform
            && session
                .points
                .first()
                .is_some_and(|first| (*first - current).length() <= close_radius))
        && session
            .points
            .last()
            .is_none_or(|last| (*last - current).length() >= 1.0)
        && session.points.len() < coursecraft_course::PATH_MAX_POINTS.saturating_mul(2)
    {
        session.points.push(current);
        session.moved = true;
    }

    if (primary_released || !primary_down)
        && editor
            .ui
            .draw
            .as_ref()
            .is_some_and(|session| session.dragging)
    {
        let Some(mut session) = editor.ui.draw.take() else {
            return;
        };
        if double && session.points.len() >= min_points {
            // Finish without adding the double-click's second point.
            commit_draw(editor, tool, &session.points, false, None, None);
            return;
        }
        let Some(current) = slide_pos.filter(|pos| finite_pos(*pos)) else {
            session.dragging = false;
            editor.ui.draw = Some(session);
            return;
        };
        let near_first = session
            .points
            .first()
            .is_some_and(|first| (*first - current).length() <= close_radius);
        let closing = session.points.len() >= 3 && near_first;
        session.dragging = false;
        if closing {
            commit_draw(editor, tool, &session.points, true, None, None);
            return;
        }
        if !session.moved
            && !(is_hotspot_freeform && near_first)
            && session
                .points
                .last()
                .is_none_or(|last| (*last - current).length() >= 1.0)
        {
            session.points.push(current);
        }
        if session.points.len() >= coursecraft_course::PATH_MAX_POINTS.saturating_mul(2) {
            session.points = cap_points(&session.points, coursecraft_course::PATH_MAX_POINTS);
        }
        editor.ui.draw = Some(session);
        ui.ctx().request_repaint();
    }
    let _ = response;
}
