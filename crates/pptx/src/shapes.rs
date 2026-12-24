//! Shape, custom geometry, connector, fill, outline, and effect extraction for PPTX.

use std::collections::HashMap;

use coursecraft_course::{
    Align, Autofit, Color, ConnectorStyle, DashStyle, FillStyle, Glow, Glue, GradientStop, LineEnd,
    LineJoin, Object, ObjectKind, Outline, Path, PathPoint, PathStyle, Point, Rect, Shadow,
    ShapeKind, ShapeText, TextStyle, Timing, path_frame_and_points,
};

use crate::master_layout::{GroupTransform, SlideLayout, clamp_object_frame, sp_frame};
use crate::pictures::{extract_effect_3d, extract_picture_effects, extract_picture_fill};
use crate::tables_charts::blend_hex_colors;
use crate::text::{ExtractedShape, ExtractedText, TextLinkContext, extract_text_runs};
use crate::theme::{ThemePalette, resolve_first_color_child, resolve_solid_fill};
use crate::xml_tree::{XmlNode, attr_f64, parse_emu, parse_emu_offset};
use crate::{SkipKind, SlideContext, SlideTracker};

/// A point in the coordinate space of one geometry helper.
type Pt = (f32, f32);

/// A raw `a:stCxn` / `a:endCxn` attachment waiting for its target.
pub(crate) struct PendingConnectorEnd {
    pub(crate) target: String,
    pub(crate) idx: Option<u8>,
}

pub(crate) struct PendingConnector {
    pub(crate) connector: String,
    pub(crate) start: Option<PendingConnectorEnd>,
    pub(crate) end: Option<PendingConnectorEnd>,
}

struct GlueTarget {
    frame: Rect,
    rectangle_like: bool,
    connector: bool,
}

fn source_site(frame: Rect, site: u8) -> Point {
    match site % 4 {
        0 => Point {
            x: frame.x + frame.w * 0.5,
            y: frame.y,
        },
        1 => Point {
            x: frame.x + frame.w,
            y: frame.y + frame.h * 0.5,
        },
        2 => Point {
            x: frame.x + frame.w * 0.5,
            y: frame.y + frame.h,
        },
        _ => Point {
            x: frame.x,
            y: frame.y + frame.h * 0.5,
        },
    }
}

fn nearest_site(frame: Rect, point: Point) -> u8 {
    let mut best = (f32::INFINITY, 0u8);
    for site in 0..4u8 {
        let candidate = source_site(frame, site);
        let dx = candidate.x - point.x;
        let dy = candidate.y - point.y;
        let distance = dx * dx + dy * dy;
        if distance.is_finite() && distance < best.0 {
            best = (distance, site);
        }
    }
    best.1
}

/// DrawingML's rectangle connection indices are 0 top, 1 left, 2 bottom and 3
/// right; ours are 0 top, 1 right, 2 bottom and 3 left.
fn rectangle_site(idx: u8) -> u8 {
    match idx % 4 {
        0 => 0,
        1 => 3,
        2 => 2,
        _ => 1,
    }
}

pub(crate) fn resolve_connector_glues(objects: &mut [Object], tracker: &mut SlideTracker) {
    if tracker.pending_connectors.is_empty() {
        return;
    }
    let targets: HashMap<String, GlueTarget> = objects
        .iter()
        .map(|object| {
            let rectangle_like = matches!(
                &object.kind,
                ObjectKind::Shape { shape, .. }
                    if matches!(
                        shape,
                        ShapeKind::Rectangle
                            | ShapeKind::RoundedRectangle
                            | ShapeKind::SnipSingleCorner
                            | ShapeKind::SnipSameSide
                            | ShapeKind::SnipDiagonal
                            | ShapeKind::SnipRound
                            | ShapeKind::RoundSingleCorner
                            | ShapeKind::RoundSameSide
                            | ShapeKind::RoundDiagonal
                    )
            );
            (
                object.id.clone(),
                GlueTarget {
                    frame: object.frame,
                    rectangle_like,
                    connector: matches!(&object.kind, ObjectKind::Path { path } if path.connector.is_some()),
                },
            )
        })
        .collect();
    let pending: HashMap<String, PendingConnector> = tracker
        .pending_connectors
        .drain(..)
        .map(|pending| (pending.connector.clone(), pending))
        .collect();

    for object in objects.iter_mut() {
        let Some(pending) = pending.get(&object.id) else {
            continue;
        };
        let ObjectKind::Path { path } = &mut object.kind else {
            continue;
        };
        if path.connector.is_none() {
            continue;
        }
        let points = path.slide_points(&object.frame);
        let (Some(&start), Some(&end)) = (points.first(), points.last()) else {
            continue;
        };
        if let Some(connection) = &pending.start
            && let Some(target_id) = tracker
                .pptx_ids
                .get(&connection.target)
                .and_then(|ids| ids.last())
            && let Some(target) = targets.get(target_id)
            && !target.connector
        {
            let site = if target.rectangle_like {
                connection
                    .idx
                    .map(rectangle_site)
                    .unwrap_or_else(|| nearest_site(target.frame, start))
            } else {
                nearest_site(target.frame, start)
            };
            path.start_glue = Some(Glue {
                object: target_id.clone(),
                site,
            });
        }
        if let Some(connection) = &pending.end
            && let Some(target_id) = tracker
                .pptx_ids
                .get(&connection.target)
                .and_then(|ids| ids.last())
            && let Some(target) = targets.get(target_id)
            && !target.connector
        {
            let site = if target.rectangle_like {
                connection
                    .idx
                    .map(rectangle_site)
                    .unwrap_or_else(|| nearest_site(target.frame, end))
            } else {
                nearest_site(target.frame, end)
            };
            path.end_glue = Some(Glue {
                object: target_id.clone(),
                site,
            });
        }
    }
}

pub(crate) fn xfrm_flips(xfrm: Option<&XmlNode>) -> (bool, bool) {
    let flag = |name: &str| {
        xfrm.and_then(|xfrm| xfrm.attr(name))
            .is_some_and(|value| value == "1" || value == "true")
    };
    (flag("flipH"), flag("flipV"))
}

/// Read `a:xfrm@rot` in 60000ths of a degree. Missing or hostile values mean
/// no rotation. The result is normalised into `0..360`.
pub(crate) fn xfrm_rotation(xfrm: Option<&XmlNode>) -> f64 {
    let Some(value) = xfrm.and_then(|xfrm| xfrm.attr("rot")) else {
        return 0.0;
    };
    let Ok(raw) = value.trim().parse::<f64>() else {
        return 0.0;
    };
    if !raw.is_finite() || raw.abs() > 360_000_000.0 {
        return 0.0;
    }
    (raw / 60_000.0).rem_euclid(360.0)
}

/// The two slide-space ends of a straight connector in `frame`.
///
/// DrawingML's default runs from top-left to bottom-right. A flip mirrors the
/// relevant axis, which is what makes every diagonal corner choice correct.
fn connector_points(frame: Rect, flip_h: bool, flip_v: bool) -> [Point; 2] {
    let left = frame.x;
    let right = frame.x + frame.w;
    let top = frame.y;
    let bottom = frame.y + frame.h;
    let start = Point {
        x: if flip_h { right } else { left },
        y: if flip_v { bottom } else { top },
    };
    let end = Point {
        x: if flip_h { left } else { right },
        y: if flip_v { top } else { bottom },
    };
    [start, end]
}

fn line_end_from(ln: Option<&XmlNode>, name: &str) -> LineEnd {
    let Some(ln) = ln else {
        return LineEnd::None;
    };
    let Some(node) = ln.child(name) else {
        return LineEnd::None;
    };
    match node.attr("type") {
        Some("triangle" | "stealth") => LineEnd::Arrow,
        Some("arrow") => LineEnd::OpenArrow,
        Some("diamond") => LineEnd::Diamond,
        Some("oval") => LineEnd::Dot,
        _ => LineEnd::None,
    }
}

fn path_outline(sp_pr: &XmlNode, layout: SlideLayout, theme: &ThemePalette) -> Outline {
    if let Some(outline) = extract_outline(sp_pr, layout, theme) {
        return outline;
    }
    let ln_has_no_fill = sp_pr
        .child("ln")
        .is_some_and(|ln| ln.child("noFill").is_some());
    // An explicit `noFill` means the author drew no line. So does an empty `a:ln`
    // on a filled path, while an empty one on a bare line must stay visible.
    if ln_has_no_fill || (sp_pr.child("ln").is_some() && sp_pr.child("solidFill").is_some()) {
        Outline {
            color: Color("#00000000".to_owned()),
            width: 0.0,
            dash: DashStyle::Solid,
            dash_pattern: None,
            join: LineJoin::Miter,
            miter_limit: None,
        }
    } else {
        Outline {
            color: Color("#000000".to_owned()),
            width: 1.0,
            dash: DashStyle::Solid,
            dash_pattern: None,
            join: LineJoin::Miter,
            miter_limit: None,
        }
    }
}

fn solid_fill(sp_pr: &XmlNode, theme: &ThemePalette) -> Option<Color> {
    resolve_solid_fill(sp_pr, theme)
}

/// Read a colour node (`srgbClr`, `schemeClr`, etc.), falling back to `#D9D9D9`.
pub(crate) fn node_color(node: &XmlNode, theme: &ThemePalette) -> Color {
    resolve_first_color_child(node, theme).unwrap_or_else(|| Color("#D9D9D9".to_owned()))
}

/// `a:gradFill` into a linear or radial [`FillStyle`].
pub(crate) fn extract_gradient_fill(grad: &XmlNode, theme: &ThemePalette) -> Option<FillStyle> {
    let mut stops: Vec<GradientStop> = Vec::new();
    if let Some(list) = grad.child("gsLst") {
        for stop in list.children_named("gs") {
            let position = attr_f64(stop, "pos")
                .map(|value| (value / 100_000.0).clamp(0.0, 1.0) as f32)
                .unwrap_or(0.0);
            stops.push(GradientStop {
                color: node_color(stop, theme),
                position,
            });
        }
    }
    if stops.is_empty() {
        return None;
    }
    stops.sort_by(|a, b| a.position.total_cmp(&b.position));
    stops.truncate(coursecraft_course::MAX_GRADIENT_STOPS);
    if stops.len() < 2 {
        return None;
    }
    if let Some(line) = grad.child("lin") {
        let angle = attr_f64(line, "ang")
            .map(|value| (value / 60_000.0).rem_euclid(360.0) as f32)
            .unwrap_or(0.0);
        return Some(FillStyle::Linear { angle, stops });
    }
    if let Some(path) = grad.child("path") {
        let center = path.child("fillToRect").map_or([0.5, 0.5], |rect| {
            let left = attr_f64(rect, "l").unwrap_or(50_000.0) / 100_000.0;
            let right = attr_f64(rect, "r").unwrap_or(50_000.0) / 100_000.0;
            let top = attr_f64(rect, "t").unwrap_or(50_000.0) / 100_000.0;
            let bottom = attr_f64(rect, "b").unwrap_or(50_000.0) / 100_000.0;
            [
                ((left + (1.0 - right)) * 0.5).clamp(0.0, 1.0) as f32,
                ((top + (1.0 - bottom)) * 0.5).clamp(0.0, 1.0) as f32,
            ]
        });
        return Some(FillStyle::Radial { center, stops });
    }
    Some(FillStyle::Linear { angle: 0.0, stops })
}

/// `a:effectLst`'s outer shadow and glow, converted to slide pixels.
pub(crate) fn extract_effects(
    sp_pr: &XmlNode,
    layout: SlideLayout,
    theme: &ThemePalette,
) -> (Option<Shadow>, Option<Glow>) {
    let Some(effects) = sp_pr.child("effectLst") else {
        return (None, None);
    };
    let shadow = effects.child("outerShdw").map(|shadow| {
        let distance = attr_f64(shadow, "dist").unwrap_or(0.0) * layout.scale;
        let direction = (attr_f64(shadow, "dir").unwrap_or(0.0) / 60_000.0).to_radians();
        let offset_x = (distance * direction.cos()).clamp(-200.0, 200.0) as f32;
        let offset_y = (distance * direction.sin()).clamp(-200.0, 200.0) as f32;
        let blur =
            (attr_f64(shadow, "blurRad").unwrap_or(0.0) * layout.scale).clamp(0.0, 100.0) as f32;
        Shadow {
            color: node_color(shadow, theme),
            offset_x,
            offset_y,
            blur,
        }
    });
    let glow = effects.child("glow").map(|glow| Glow {
        color: node_color(glow, theme),
        size: (attr_f64(glow, "rad").unwrap_or(0.0) * layout.scale).clamp(0.0, 100.0) as f32,
    });
    (shadow, glow)
}

/// `(rotation, flip_h, flip_v)` inherited by a path object.
type PathTransform = (f64, bool, bool);

fn push_path_object(
    cx: &mut SlideContext<'_, '_>,
    name: &str,
    default_name: &str,
    frame: Rect,
    path: Path,
    transform: PathTransform,
) -> String {
    let (rotation, flip_h, flip_v) = transform;
    cx.tracker.path_count = cx.tracker.path_count.saturating_add(1);
    let id = format!("path{}", cx.tracker.path_count);
    let name = if name.is_empty() {
        format!("{default_name} {}", cx.tracker.path_count)
    } else {
        name.to_owned()
    };
    let frame = clamp_object_frame(frame, cx.tracker);
    cx.objects.push(Object {
        former_group: None,
        place: None,
        button_set: None,
        id: id.clone(),
        name,
        kind: ObjectKind::Path { path },
        frame,
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".to_owned(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: normalized_pptx_rotation(rotation),
        flip_h,
        flip_v,
        opacity: 1.0,
        shadow: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });
    id
}

/// PPTX angles are clockwise degrees; clamp them into the model's range.
pub(crate) fn normalized_pptx_rotation(rotation: f64) -> f32 {
    if !rotation.is_finite() {
        return 0.0;
    }
    let degrees = rotation.rem_euclid(360.0);
    #[allow(clippy::cast_possible_truncation)]
    let degrees = degrees as f32;
    coursecraft_course::normalize_rotation(degrees)
}

fn connection_end(node: &XmlNode, name: &str) -> Option<PendingConnectorEnd> {
    let end = node.child(name)?;
    let target = end.attr("id")?.trim();
    if target.is_empty() {
        return None;
    }
    let idx = end
        .attr("idx")
        .and_then(|value| value.trim().parse::<u32>().ok())
        .map(|value| {
            #[allow(clippy::cast_possible_truncation)]
            let value = value.min(u32::from(u8::MAX)) as u8;
            value
        });
    Some(PendingConnectorEnd {
        target: target.to_owned(),
        idx,
    })
}

/// Import a `p:cxnSp` connector as a two-point path.
pub(crate) fn process_connector(
    cxn: &XmlNode,
    transform: GroupTransform,
    cx: &mut SlideContext<'_, '_>,
) {
    let name = cxn
        .child("nvCxnSpPr")
        .and_then(|nv| nv.child("cNvPr"))
        .and_then(|c| c.attr("name"))
        .unwrap_or("")
        .to_string();
    let start_connection = connection_end(cxn, "stCxn");
    let end_connection = connection_end(cxn, "endCxn");
    let Some((emu_x, emu_y, emu_w, emu_h)) = sp_frame(cxn) else {
        cx.tracker
            .report_skip(SkipKind::Connector, "Connector missing off or ext geometry");
        return;
    };
    let (root_x, root_y, root_w, root_h) = transform.apply(emu_x, emu_y, emu_w, emu_h);
    let frame = cx.layout.to_slide_px(root_x, root_y, root_w, root_h);
    let sp_pr = cxn.child("spPr");
    let xfrm = sp_pr.and_then(|p| p.child("xfrm"));
    let (own_flip_h, own_flip_v) = xfrm_flips(xfrm);
    let own_rotation = xfrm_rotation(xfrm);
    let (rotation, obj_flip_h, obj_flip_v) =
        transform.resolve_rotation_and_flips(own_rotation, false, false);
    let preset = sp_pr
        .and_then(|p| p.child("prstGeom"))
        .and_then(|g| g.attr("prst"));
    let connector = match preset {
        Some(preset) if preset.starts_with("bentConnector") => ConnectorStyle::Elbow,
        Some(preset) if preset.starts_with("curvedConnector") => ConnectorStyle::Curved,
        _ => ConnectorStyle::Straight,
    };
    let shape_style = extract_shape_style(cxn, cx.theme);
    let outline = resolve_path_outline(sp_pr, &shape_style, *cx.layout, cx.theme);
    let ln = sp_pr.and_then(|p| p.child("ln"));
    let start_end = line_end_from(ln, "headEnd");
    let end_end = line_end_from(ln, "tailEnd");
    let points = connector_points(frame, own_flip_h, own_flip_v);
    let Some((path_frame, fractions)) = path_frame_and_points(&points) else {
        cx.tracker.report_skip(
            SkipKind::InvalidGeometry,
            "Connector geometry has no usable frame",
        );
        return;
    };
    let path = Path {
        points: fractions,
        style: PathStyle::Straight,
        closed: false,
        subpaths: Vec::new(),
        fill: None,
        fill_style: None,
        outline,
        start_end,
        end_end,
        connector: Some(connector),
        start_glue: None,
        end_glue: None,
        text: None,
    };
    let connector = push_path_object(
        cx,
        &name,
        "Connector",
        path_frame,
        path,
        (rotation, obj_flip_h, obj_flip_v),
    );
    if start_connection.is_some() || end_connection.is_some() {
        cx.tracker.pending_connectors.push(PendingConnector {
            connector,
            start: start_connection,
            end: end_connection,
        });
    }
}

fn parse_coord(node: &XmlNode, name: &str) -> Option<f32> {
    let value = node.attr(name)?.trim().parse::<f64>().ok()?;
    if !value.is_finite() || value.abs() > 1e9 {
        return None;
    }
    #[allow(clippy::cast_possible_truncation)]
    Some(value as f32)
}

fn path_point(node: &XmlNode) -> Option<Pt> {
    let pt = node.child("pt")?;
    Some((parse_coord(pt, "x")?, parse_coord(pt, "y")?))
}

fn sample_cubic(p0: Pt, p1: Pt, p2: Pt, p3: Pt, out: &mut Vec<Pt>) {
    let steps = 32usize;
    for i in 1..=steps {
        #[allow(clippy::cast_precision_loss)]
        let t = i as f32 / steps as f32;
        let u = 1.0 - t;
        let x =
            u * u * u * p0.0 + 3.0 * u * u * t * p1.0 + 3.0 * u * t * t * p2.0 + t * t * t * p3.0;
        let y =
            u * u * u * p0.1 + 3.0 * u * u * t * p1.1 + 3.0 * u * t * t * p2.1 + t * t * t * p3.1;
        out.push((x, y));
    }
}

fn sample_quad(p0: Pt, p1: Pt, p2: Pt, out: &mut Vec<Pt>) {
    let steps = 24usize;
    for i in 1..=steps {
        #[allow(clippy::cast_precision_loss)]
        let t = i as f32 / steps as f32;
        let u = 1.0 - t;
        out.push((
            u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0,
            u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1,
        ));
    }
}

fn sample_arc(current: Pt, rx: f32, ry: f32, start_angle: f32, swing: f32, out: &mut Vec<Pt>) {
    if rx <= 0.0 || ry <= 0.0 || !swing.is_finite() {
        return;
    }
    let centre = (
        current.0 - rx * start_angle.cos(),
        current.1 - ry * start_angle.sin(),
    );
    let steps = ((swing.abs() / (std::f32::consts::PI / 36.0)).ceil() as usize).clamp(2, 256);
    for i in 1..=steps {
        #[allow(clippy::cast_precision_loss)]
        let t = i as f32 / steps as f32;
        let angle = start_angle + swing * t;
        out.push((centre.0 + rx * angle.cos(), centre.1 + ry * angle.sin()));
    }
}

/// Flatten all `<a:path>` elements and their subpaths in `a:custGeom` into slide paths.
fn custom_geometry_paths(
    sp_pr: &XmlNode,
    frame: Rect,
    text_info: &ExtractedText,
    shape_style: &ShapeStyle,
    cx: &mut SlideContext<'_, '_>,
) -> Vec<Path> {
    let Some(path_lst) = sp_pr.child("custGeom").and_then(|c| c.child("pathLst")) else {
        return Vec::new();
    };
    let mut result = Vec::new();
    let frame_w = if frame.w > 0.0 { frame.w } else { 1.0 };
    let frame_h = if frame.h > 0.0 { frame.h } else { 1.0 };

    let fill_style = sp_pr
        .child("gradFill")
        .and_then(|grad| extract_gradient_fill(grad, cx.theme))
        .or_else(|| {
            sp_pr.child("blipFill").and_then(|blip_fill| {
                extract_picture_fill(blip_fill, cx).map(|(src, mode, tile_scale)| {
                    FillStyle::Picture {
                        src,
                        mode,
                        tile_scale,
                    }
                })
            })
        });
    let has_explicit_fill = sp_pr.child("noFill").is_some()
        || sp_pr.child("solidFill").is_some()
        || sp_pr.child("gradFill").is_some()
        || sp_pr.child("blipFill").is_some()
        || sp_pr.child("pattFill").is_some();
    let solid = if sp_pr.child("noFill").is_some() {
        None
    } else if has_explicit_fill {
        solid_fill(sp_pr, cx.theme)
    } else {
        shape_style.fill_color.clone()
    };
    let outline = resolve_path_outline(Some(sp_pr), shape_style, *cx.layout, cx.theme);
    let ln = sp_pr.child("ln");
    let start_end = line_end_from(ln, "headEnd");
    let end_end = line_end_from(ln, "tailEnd");

    // One `<p:sp>` may hold many `<a:path>` elements and each becomes an
    // object, so they count against the per-slide shape cap (N81).
    let room = cx
        .limits
        .max_shapes_per_slide
        .saturating_sub(cx.objects.len());
    for path_node in path_lst.children_named("path") {
        if result.len() >= room {
            cx.tracker.report_skip(
                SkipKind::CustomGeometry,
                "Custom geometry had more paths than the shape limit; extra paths were skipped",
            );
            break;
        }
        let local_w = parse_coord(path_node, "w").filter(|value| *value > 0.0);
        let local_h = parse_coord(path_node, "h").filter(|value| *value > 0.0);
        let scale_x = local_w.map_or(1.0, |w| if frame.w > 0.0 { frame.w / w } else { 1.0 });
        let scale_y = local_h.map_or(1.0, |h| if frame.h > 0.0 { frame.h / h } else { 1.0 });
        let no_fill = path_node.attr("fill") == Some("none");
        let no_stroke =
            path_node.attr("stroke") == Some("0") || path_node.attr("stroke") == Some("false");

        let mut contours: Vec<(Vec<Pt>, bool)> = Vec::new();
        let mut local: Vec<Pt> = Vec::new();
        let mut current: Option<Pt> = None;
        let mut closed = false;

        for command in &path_node.children {
            match command.name.as_str() {
                "moveTo" => {
                    if let Some(point) = path_point(command) {
                        if local.len() >= 2 {
                            contours.push((std::mem::take(&mut local), closed));
                            closed = false;
                        } else {
                            local.clear();
                        }
                        local.push(point);
                        current = Some(point);
                    }
                }
                "lnTo" => {
                    if let Some(point) = path_point(command)
                        && local.len() < coursecraft_course::PATH_MAX_POINTS
                    {
                        local.push(point);
                        current = Some(point);
                    }
                }
                "cubicBezTo" => {
                    let Some(from) = current else {
                        continue;
                    };
                    let controls: Vec<Pt> = command
                        .children_named("pt")
                        .filter_map(|pt| Some((parse_coord(pt, "x")?, parse_coord(pt, "y")?)))
                        .collect();
                    if let (Some(&c1), Some(&c2), Some(&end)) =
                        (controls.first(), controls.get(1), controls.get(2))
                        && local.len() < coursecraft_course::PATH_MAX_POINTS
                    {
                        sample_cubic(from, c1, c2, end, &mut local);
                        current = Some(end);
                    }
                }
                "quadBezTo" => {
                    let Some(from) = current else {
                        continue;
                    };
                    let controls: Vec<Pt> = command
                        .children_named("pt")
                        .filter_map(|pt| Some((parse_coord(pt, "x")?, parse_coord(pt, "y")?)))
                        .collect();
                    if let (Some(&c1), Some(&end)) = (controls.first(), controls.get(1))
                        && local.len() < coursecraft_course::PATH_MAX_POINTS
                    {
                        sample_quad(from, c1, end, &mut local);
                        current = Some(end);
                    }
                }
                "arcTo" => {
                    let Some(from) = current else {
                        continue;
                    };
                    let rx = parse_coord(command, "wR").unwrap_or(0.0);
                    let ry = parse_coord(command, "hR").unwrap_or(0.0);
                    let start = parse_coord(command, "stAng").unwrap_or(0.0) / 60_000.0
                        * std::f32::consts::PI
                        / 180.0;
                    let swing = parse_coord(command, "swAng").unwrap_or(0.0) / 60_000.0
                        * std::f32::consts::PI
                        / 180.0;
                    if local.len() < coursecraft_course::PATH_MAX_POINTS {
                        sample_arc(from, rx, ry, start, swing, &mut local);
                        current = local.last().copied();
                    }
                }
                "close" => closed = true,
                _ => {}
            }
        }
        if local.len() >= 2 {
            contours.push((local, closed));
        }

        let to_fractions = |pts: &[Pt]| -> Vec<PathPoint> {
            pts.iter()
                .filter(|(x, y)| x.is_finite() && y.is_finite())
                .take(coursecraft_course::PATH_MAX_POINTS)
                .map(|&(x, y)| {
                    let slide_x = frame.x + x * scale_x;
                    let slide_y = frame.y + y * scale_y;
                    PathPoint {
                        x: ((slide_x - frame.x) / frame_w).clamp(0.0, 1.0),
                        y: ((slide_y - frame.y) / frame_h).clamp(0.0, 1.0),
                    }
                })
                .collect()
        };

        let mut converted: Vec<(Vec<PathPoint>, bool)> = contours
            .into_iter()
            .filter_map(|(pts, cl)| {
                let fracs = to_fractions(&pts);
                (fracs.len() >= 2).then_some((fracs, cl))
            })
            .collect();
        if converted.is_empty() {
            continue;
        }
        let (first_pts, first_closed) = converted.remove(0);
        let subpaths = converted
            .into_iter()
            .map(|(points, cl)| coursecraft_course::PathSubpath { points, closed: cl })
            .collect();
        let path_closed = first_closed && !no_fill;
        let path_outline = if no_stroke {
            Outline {
                color: outline.color.clone(),
                width: 0.0,
                dash: outline.dash,
                dash_pattern: outline.dash_pattern.clone(),
                join: outline.join,
                miter_limit: outline.miter_limit,
            }
        } else {
            outline.clone()
        };
        let attach_text = result.is_empty() && text_info.has_text;
        result.push(Path {
            points: first_pts,
            style: PathStyle::Straight,
            closed: path_closed,
            subpaths,
            fill: if path_closed {
                solid
                    .clone()
                    .or_else(|| fill_style.as_ref().map(|_| Color("#D9D9D9".to_string())))
            } else {
                None
            },
            fill_style: if path_closed {
                fill_style.clone()
            } else {
                None
            },
            outline: path_outline,
            start_end,
            end_end,
            connector: None,
            start_glue: None,
            end_glue: None,
            text: if attach_text {
                Some(ShapeText {
                    text: text_info.text.clone(),
                    style: text_info.style.clone(),
                    runs: text_info.runs.clone(),
                    paragraphs: text_info.paragraphs.clone(),
                    autofit: text_info.autofit,
                })
            } else {
                None
            },
        });
    }
    result
}

/// Process a single `<p:sp>` shape or text box.
pub(crate) fn process_shape(
    sp: &XmlNode,
    transform: GroupTransform,
    cx: &mut SlideContext<'_, '_>,
) {
    let name = sp
        .child("nvSpPr")
        .and_then(|nv| nv.child("cNvPr"))
        .and_then(|c| c.attr("name"))
        .unwrap_or("")
        .to_string();

    let is_title_ph = sp
        .child("nvSpPr")
        .and_then(|nv| nv.child("nvPr"))
        .and_then(|np| np.child("ph"))
        .and_then(|ph| ph.attr("type"))
        .is_some_and(|t| t == "title" || t == "ctrTitle");

    let is_any_ph = sp
        .child("nvSpPr")
        .and_then(|nv| nv.child("nvPr"))
        .and_then(|np| np.child("ph"))
        .is_some();

    let ph = sp
        .child("nvSpPr")
        .and_then(|nv| nv.child("nvPr"))
        .and_then(|np| np.child("ph"));

    let own_xfrm = sp.child("spPr").and_then(|p| p.child("xfrm"));
    if own_xfrm.is_none() && ph.is_none() {
        return;
    }
    let own_rotation = xfrm_rotation(own_xfrm);
    let (own_flip_h, own_flip_v) = xfrm_flips(own_xfrm);
    let (object_rotation, object_flip_h, object_flip_v) =
        transform.resolve_rotation_and_flips(own_rotation, own_flip_h, own_flip_v);

    let inheritance = cx.resolver.resolve_text_inheritance(
        cx.entries,
        cx.layout_path.as_deref(),
        ph.and_then(|p| p.attr("type")),
        ph.and_then(|p| p.attr("idx")),
        is_any_ph,
    );

    let mut text_info = sp
        .child("txBody")
        .map(|tx| {
            extract_text_runs(
                tx,
                *cx.layout,
                Some(TextLinkContext {
                    slide_rels: cx.slide_rels,
                    slide_parts: cx.slide_parts,
                }),
                cx.theme,
                Some(&inheritance),
            )
        })
        .unwrap_or(ExtractedText {
            text: String::new(),
            style: TextStyle::default(),
            runs: Vec::new(),
            paragraphs: Vec::new(),
            autofit: Autofit::None,
            has_text: false,
            replaced_bullets: 0,
        });
    if text_info.replaced_bullets > 0 {
        cx.tracker.report_skip(
            SkipKind::BulletSymbol,
            "Bullet symbol replaced with a plain bullet",
        );
    }

    let shape_style = extract_shape_style(sp, cx.theme);
    apply_shape_font_style(&mut text_info, &shape_style);

    // PowerPoint centres text in autoshapes and in centred-title/subtitle
    // placeholders unless the paragraph says otherwise; text boxes stay left.
    let explicit_align = sp
        .child("txBody")
        .and_then(|tx| tx.children_named("p").next())
        .and_then(|p| p.child("pPr"))
        .and_then(|p_pr| p_pr.attr("algn"))
        .is_some();
    let is_text_box = sp
        .child("nvSpPr")
        .and_then(|nv| nv.child("cNvSpPr"))
        .and_then(|c| c.attr("txBox"))
        .is_some_and(|v| v == "1" || v == "true");
    let is_autoshape = sp.child("spPr").and_then(|p| p.child("prstGeom")).is_some()
        && ph.is_none()
        && !is_text_box;
    let centred_ph = ph
        .and_then(|p| p.attr("type"))
        .is_some_and(|t| t == "ctrTitle" || t == "subTitle");
    if !explicit_align && (is_autoshape || centred_ph) {
        text_info.style.align = Align::Center;
    }

    // Placeholder sizes normally come from the layout/master text styles, which
    // aren't read. Without an explicit run size, use the standard Office
    // defaults so a title doesn't import as body-sized text.
    if let Some(ph) = ph
        && !text_info.runs.iter().any(|r| r.size.is_some())
    {
        let pt = match ph.attr("type") {
            Some("title" | "ctrTitle") => 44.0,
            Some("subTitle") => 24.0,
            _ => 28.0,
        };
        let px = (pt * (4.0 / 3.0) * cx.layout.font_scale()).clamp(1.0, 400.0);
        if px.is_finite() {
            text_info.style.size = px as f32;
        }
    }

    if is_title_ph && cx.slide_title.is_none() && text_info.has_text {
        let first_line = text_info.text.lines().next().unwrap_or("").trim();
        let extracted_title: String = first_line.chars().take(200).collect();
        if !extracted_title.is_empty() {
            *cx.slide_title = Some(extracted_title);
        }
    }

    // Placeholders without text are skipped
    if is_any_ph && !text_info.has_text {
        cx.tracker.report_skip(
            SkipKind::EmptyPlaceholder,
            "Placeholder without text skipped",
        );
        return;
    }

    let (emu_x, emu_y, emu_w, emu_h) = if let Some(xfrm) = own_xfrm {
        let (Some(off_node), Some(ext_node)) = (xfrm.child("off"), xfrm.child("ext")) else {
            cx.tracker.report_skip(
                SkipKind::InvalidGeometry,
                "Shape missing off or ext geometry",
            );
            return;
        };

        let (Some(emu_x), Some(emu_y), Some(emu_w), Some(emu_h)) = (
            off_node.attr("x").and_then(parse_emu_offset),
            off_node.attr("y").and_then(parse_emu_offset),
            ext_node.attr("cx").and_then(parse_emu),
            ext_node.attr("cy").and_then(parse_emu),
        ) else {
            cx.tracker.report_skip(
                SkipKind::InvalidGeometry,
                "Shape EMU coordinates invalid or huge",
            );
            return;
        };
        (emu_x, emu_y, emu_w, emu_h)
    } else {
        // Placeholder with inherited geometry: layout, then master.
        let resolved = ph.and_then(|ph| {
            cx.resolver.resolve(
                cx.entries,
                cx.layout_path.as_deref(),
                ph.attr("type"),
                ph.attr("idx"),
            )
        });
        let Some(frame) = resolved else {
            cx.tracker.report_skip(
                SkipKind::InvalidGeometry,
                "Placeholder without position skipped",
            );
            return;
        };
        frame
    };

    let (root_x, root_y, root_w, root_h) = transform.apply(emu_x, emu_y, emu_w, emu_h);
    let frame = cx.layout.to_slide_px(root_x, root_y, root_w, root_h);

    let empty_sp_pr = XmlNode {
        name: "spPr".to_string(),
        attributes: Vec::new(),
        text: String::new(),
        children: Vec::new(),
    };
    let sp_pr = sp.child("spPr").unwrap_or(&empty_sp_pr);

    // A preset `line` autoshape is a two-point drawn line, not a filled band.
    if sp_pr
        .child("prstGeom")
        .and_then(|geometry| geometry.attr("prst"))
        == Some("line")
    {
        let (flip_h, flip_v) = xfrm_flips(own_xfrm);
        let points = connector_points(frame, flip_h, flip_v);
        if let Some((path_frame, fractions)) = path_frame_and_points(&points) {
            let ln = sp_pr.child("ln");
            let outline = resolve_path_outline(Some(sp_pr), &shape_style, *cx.layout, cx.theme);
            let path = Path {
                points: fractions,
                style: PathStyle::Straight,
                closed: false,
                subpaths: Vec::new(),
                fill: None,
                fill_style: None,
                outline,
                start_end: line_end_from(ln, "headEnd"),
                end_end: line_end_from(ln, "tailEnd"),
                connector: None,
                start_glue: None,
                end_glue: None,
                text: None,
            };
            let (line_rot, line_fh, line_fv) =
                transform.resolve_rotation_and_flips(own_rotation, false, false);
            push_path_object(
                cx,
                &name,
                "Line",
                path_frame,
                path,
                (line_rot, line_fh, line_fv),
            );
        }
        return;
    }

    // `a:custGeom/a:pathLst` becomes drawn path(s) with all subpaths, curves, fills and text.
    if sp_pr.child("custGeom").is_some() {
        let paths = custom_geometry_paths(sp_pr, frame, &text_info, &shape_style, cx);
        if paths.is_empty() {
            cx.tracker.report_skip(
                SkipKind::CustomGeometry,
                "Custom geometry shape had no usable path",
            );
        } else {
            for path in paths {
                push_path_object(
                    cx,
                    &name,
                    "Freeform",
                    frame,
                    path,
                    (object_rotation, object_flip_h, object_flip_v),
                );
            }
        }
        return;
    }

    let shape_info = extract_shape_info(sp_pr, &shape_style, cx);
    if shape_info.is_custom {
        cx.tracker
            .report_skip(SkipKind::CustomGeometry, "Custom geometry shape skipped");
        return;
    }

    let is_tx_box = sp
        .child("nvSpPr")
        .and_then(|nv| nv.child("cNvSpPr"))
        .and_then(|c| c.attr("txBox"))
        == Some("1");

    // Determine what objects to emit
    match (shape_info.kind, shape_info.fill) {
        (Some(ShapeKind::Rectangle), Some(ref fill))
            if is_tx_box
                && fill.0 == "#00000000"
                && shape_info.fill_style.is_none()
                && text_info.has_text =>
        {
            cx.tracker.text_count = cx.tracker.text_count.saturating_add(1);
            let text_id = format!("text{}", cx.tracker.text_count);
            let text_name = if name.is_empty() {
                format!("Text {}", cx.tracker.text_count)
            } else {
                name
            };
            let frame = clamp_object_frame(frame, cx.tracker);
            cx.objects.push(Object {
                former_group: None,
                place: None,
                button_set: None,
                id: text_id,
                name: text_name,
                kind: ObjectKind::Text {
                    fill: None,
                    text: text_info.text,
                    style: text_info.style,
                    runs: text_info.runs,
                    paragraphs: text_info.paragraphs,
                    autofit: text_info.autofit,
                    text_style: None,
                    outline: shape_info.outline,
                    point_text: false,
                },
                frame,
                timing: Timing::default(),
                states: Vec::new(),
                initial_state: "normal".to_string(),
                state_transition_ms: 0,
                entrance: None,
                exit: None,
                motion_paths: Vec::new(),
                emphasis: Vec::new(),
                focus_order: None,
                decorative: false,
                description: None,
                group: None,
                panel: None,
                rotation: normalized_pptx_rotation(object_rotation),
                flip_h: object_flip_h,
                flip_v: object_flip_v,
                opacity: 1.0,
                shadow: shape_info.shadow,
                glow: shape_info.glow,
                drag: None,
                locked: false,
                editor_hidden: false,
                placeholder: None,
                stretch: false,
            });
        }
        (Some(sk), Some(fill)) => {
            // Styled shape. Its text lives inside it so it moves and imports
            // with the shape.
            cx.tracker.shape_count = cx.tracker.shape_count.saturating_add(1);
            let shape_id = format!("shape{}", cx.tracker.shape_count);
            let shape_name = if name.is_empty() {
                format!("Shape {}", cx.tracker.shape_count)
            } else {
                name.clone()
            };
            let text = if text_info.has_text && coursecraft_course::shape_allows_text(sk) {
                Some(ShapeText {
                    text: text_info.text,
                    style: text_info.style,
                    runs: text_info.runs,
                    paragraphs: text_info.paragraphs,
                    autofit: text_info.autofit,
                })
            } else {
                None
            };

            let (fill, outline) = shape_fill_and_outline(sk, Some(fill), shape_info.outline);

            let frame = clamp_object_frame(frame, cx.tracker);
            cx.objects.push(Object {
                former_group: None,
                place: None,
                button_set: None,
                id: shape_id,
                name: shape_name,
                kind: ObjectKind::Shape {
                    reflection: shape_info.reflection.clone(),
                    soft_edge: shape_info.soft_edge,
                    effect_3d: shape_info.effect_3d.clone(),
                    shape: sk,
                    fill,
                    fill_style: shape_info.fill_style.clone(),
                    outline,
                    text,
                    adjust: shape_info.adjust.clone(),
                },
                frame,
                timing: Timing::default(),
                states: Vec::new(),
                initial_state: "normal".to_string(),
                state_transition_ms: 0,
                entrance: None,
                exit: None,
                motion_paths: Vec::new(),
                emphasis: Vec::new(),
                focus_order: None,
                decorative: false,
                description: None,
                group: None,
                panel: None,
                rotation: normalized_pptx_rotation(object_rotation),
                flip_h: object_flip_h,
                flip_v: object_flip_v,
                opacity: 1.0,
                shadow: shape_info.shadow.clone(),
                glow: shape_info.glow.clone(),
                drag: None,
                locked: false,
                editor_hidden: false,
                placeholder: None,
                stretch: false,
            });
        }
        (Some(sk), None) => {
            // Basic shape without explicit fill
            if sk == ShapeKind::Rectangle && text_info.has_text {
                // Text box
                cx.tracker.text_count = cx.tracker.text_count.saturating_add(1);
                let text_id = format!("text{}", cx.tracker.text_count);
                let text_name = if name.is_empty() {
                    format!("Text {}", cx.tracker.text_count)
                } else {
                    name
                };

                let frame = clamp_object_frame(frame, cx.tracker);
                cx.objects.push(Object {
                    former_group: None,
                    place: None,
                    button_set: None,
                    id: text_id,
                    name: text_name,
                    kind: ObjectKind::Text {
                        fill: None,
                        text: text_info.text,
                        style: text_info.style,
                        runs: text_info.runs,
                        paragraphs: text_info.paragraphs,
                        autofit: text_info.autofit,
                        text_style: None,
                        outline: shape_info.outline,
                        point_text: false,
                    },
                    frame,
                    timing: Timing::default(),
                    states: Vec::new(),
                    initial_state: "normal".to_string(),
                    state_transition_ms: 0,
                    entrance: None,
                    exit: None,
                    motion_paths: Vec::new(),
                    emphasis: Vec::new(),
                    focus_order: None,
                    decorative: false,
                    description: None,
                    group: None,
                    panel: None,
                    rotation: normalized_pptx_rotation(object_rotation),
                    flip_h: object_flip_h,
                    flip_v: object_flip_v,
                    opacity: 1.0,
                    shadow: None,
                    glow: None,
                    drag: None,
                    locked: false,
                    editor_hidden: false,
                    placeholder: None,
                    stretch: false,
                });
            } else {
                // Non-rectangle shape (roundRect, ellipse) defaults to #D9D9D9
                cx.tracker.shape_count = cx.tracker.shape_count.saturating_add(1);
                let shape_id = format!("shape{}", cx.tracker.shape_count);
                let shape_name = if name.is_empty() {
                    format!("Shape {}", cx.tracker.shape_count)
                } else {
                    name.clone()
                };
                let text = if text_info.has_text && coursecraft_course::shape_allows_text(sk) {
                    Some(ShapeText {
                        text: text_info.text,
                        style: text_info.style,
                        runs: text_info.runs,
                        paragraphs: text_info.paragraphs,
                        autofit: text_info.autofit,
                    })
                } else {
                    None
                };

                let (fill, outline) = shape_fill_and_outline(sk, None, shape_info.outline);

                let frame = clamp_object_frame(frame, cx.tracker);
                cx.objects.push(Object {
                    former_group: None,
                    place: None,
                    button_set: None,
                    id: shape_id,
                    name: shape_name,
                    kind: ObjectKind::Shape {
                        reflection: shape_info.reflection.clone(),
                        soft_edge: shape_info.soft_edge,
                        effect_3d: shape_info.effect_3d.clone(),
                        shape: sk,
                        fill,
                        fill_style: shape_info.fill_style.clone(),
                        outline,
                        text,
                        adjust: shape_info.adjust.clone(),
                    },
                    frame,
                    timing: Timing::default(),
                    states: Vec::new(),
                    initial_state: "normal".to_string(),
                    state_transition_ms: 0,
                    entrance: None,
                    exit: None,
                    motion_paths: Vec::new(),
                    emphasis: Vec::new(),
                    focus_order: None,
                    decorative: false,
                    description: None,
                    group: None,
                    panel: None,
                    rotation: normalized_pptx_rotation(object_rotation),
                    flip_h: object_flip_h,
                    flip_v: object_flip_v,
                    opacity: 1.0,
                    shadow: shape_info.shadow.clone(),
                    glow: shape_info.glow.clone(),
                    drag: None,
                    locked: false,
                    editor_hidden: false,
                    placeholder: None,
                    stretch: false,
                });
            }
        }
        (None, _) => {
            // No explicit preset geometry: if it has text, treat as text box
            if text_info.has_text {
                cx.tracker.text_count = cx.tracker.text_count.saturating_add(1);
                let text_id = format!("text{}", cx.tracker.text_count);
                let text_name = if name.is_empty() {
                    format!("Text {}", cx.tracker.text_count)
                } else {
                    name
                };

                let frame = clamp_object_frame(frame, cx.tracker);
                cx.objects.push(Object {
                    former_group: None,
                    place: None,
                    button_set: None,
                    id: text_id,
                    name: text_name,
                    kind: ObjectKind::Text {
                        fill: None,
                        text: text_info.text,
                        style: text_info.style,
                        runs: text_info.runs,
                        paragraphs: text_info.paragraphs,
                        autofit: text_info.autofit,
                        text_style: None,
                        outline: shape_info.outline,
                        point_text: false,
                    },
                    frame,
                    timing: Timing::default(),
                    states: Vec::new(),
                    initial_state: "normal".to_string(),
                    state_transition_ms: 0,
                    entrance: None,
                    exit: None,
                    motion_paths: Vec::new(),
                    emphasis: Vec::new(),
                    focus_order: None,
                    decorative: false,
                    description: None,
                    group: None,
                    panel: None,
                    rotation: normalized_pptx_rotation(object_rotation),
                    flip_h: object_flip_h,
                    flip_v: object_flip_v,
                    opacity: 1.0,
                    shadow: None,
                    glow: None,
                    drag: None,
                    locked: false,
                    editor_hidden: false,
                    placeholder: None,
                    stretch: false,
                });
            }
        }
    }
}

/// Resolve `(fill, outline)` for an imported [`ObjectKind::Shape`].
///
/// Line shapes (`!shape_allows_text`) cannot carry an `outline` in CourseCraft
/// and render using `fill`, so they take their colour from the OOXML stroke
/// (`<a:ln>` / `<a:lnRef>`) when present.
fn shape_fill_and_outline(
    kind: ShapeKind,
    fill: Option<Color>,
    outline: Option<Outline>,
) -> (Color, Option<Outline>) {
    if coursecraft_course::shape_allows_text(kind) {
        (
            fill.unwrap_or_else(|| Color("#D9D9D9".to_string())),
            outline,
        )
    } else {
        let color = outline
            .map(|o| o.color)
            .or(fill)
            .unwrap_or_else(|| Color("#D9D9D9".to_string()));
        (color, None)
    }
}

/// Resolved `<p:style>` quick-style fallback values for a shape or connector.
#[derive(Default)]
struct ShapeStyle {
    fill_color: Option<Color>,
    ln_color: Option<Color>,
    font_color: Option<Color>,
    font_token: Option<String>,
}

fn default_outline(color: Color) -> Outline {
    Outline {
        color,
        width: 1.0,
        dash: DashStyle::Solid,
        dash_pattern: None,
        join: LineJoin::Miter,
        miter_limit: None,
    }
}

fn resolve_path_outline(
    sp_pr: Option<&XmlNode>,
    shape_style: &ShapeStyle,
    layout: SlideLayout,
    theme: &ThemePalette,
) -> Outline {
    if sp_pr.is_none_or(|p| p.child("ln").is_none())
        && let Some(color) = &shape_style.ln_color
    {
        return default_outline(color.clone());
    }
    sp_pr.map_or_else(
        || default_outline(Color("#000000".to_owned())),
        |sp_pr| path_outline(sp_pr, layout, theme),
    )
}

/// Extract `<p:style>` (`<a:fillRef>`, `<a:lnRef>`, `<a:fontRef>`) fallbacks from `<p:sp>` or `<p:cxnSp>`.
fn extract_shape_style(shape_node: &XmlNode, theme: &ThemePalette) -> ShapeStyle {
    let Some(style) = shape_node.child("style") else {
        return ShapeStyle::default();
    };
    let fill_color = style.child("fillRef").and_then(|node| {
        let idx = node
            .attr("idx")
            .and_then(|v| v.trim().parse::<u32>().ok())?;
        (idx > 0)
            .then(|| resolve_first_color_child(node, theme))
            .flatten()
    });
    let ln_color = style.child("lnRef").and_then(|node| {
        let idx = node
            .attr("idx")
            .and_then(|v| v.trim().parse::<u32>().ok())?;
        (idx > 0)
            .then(|| resolve_first_color_child(node, theme))
            .flatten()
    });
    let (font_color, font_token) = style.child("fontRef").map_or((None, None), |node| {
        let color = resolve_first_color_child(node, theme);
        let token = match node.attr("idx") {
            Some("major") => Some("+mj-lt".to_string()),
            Some("minor") => Some("+mn-lt".to_string()),
            _ => None,
        };
        (color, token)
    });
    ShapeStyle {
        fill_color,
        ln_color,
        font_color,
        font_token,
    }
}

/// Apply `<a:fontRef>` fallback colour and theme font token to text runs without explicit overrides.
fn apply_shape_font_style(text_info: &mut ExtractedText, shape_style: &ShapeStyle) {
    if let Some(color) = &shape_style.font_color {
        text_info.style.color = color.clone();
        for run in &mut text_info.runs {
            if run.color.is_none() {
                run.color = Some(color.clone());
            }
        }
    }
    if let Some(token) = &shape_style.font_token {
        text_info.style.font = token.clone();
        for run in &mut text_info.runs {
            if run.font.is_none() {
                run.font = Some(token.clone());
            }
        }
    }
}

/// Extract shape geometry, fill and effects from `<p:spPr>`.
fn extract_shape_info(
    sp_pr: &XmlNode,
    shape_style: &ShapeStyle,
    cx: &mut SlideContext<'_, '_>,
) -> ExtractedShape {
    let mut kind = None;
    let mut adjust = Vec::new();
    let mut is_custom = false;

    if sp_pr.child("custGeom").is_some() {
        is_custom = true;
    } else if let Some(prst) = sp_pr.child("prstGeom") {
        match prst.attr("prst") {
            Some(name) => match coursecraft_course::shape_kind_for_ooxml(name) {
                Some(kind_value) => {
                    kind = Some(kind_value);
                    adjust = map_adjust(kind_value, name, prst.child("avLst"));
                }
                None => is_custom = true,
            },
            None => is_custom = true,
        }
        if kind.is_some() && adjust.is_empty() && has_adjustment_value(prst.child("avLst")) {
            cx.tracker.report_skip(
                SkipKind::ShapeAdjustment,
                "Shape adjustment values ignored; the default proportions are used",
            );
        }
    }

    let mut fill = None;
    let mut fill_style = None;
    if sp_pr.child("noFill").is_some() {
        fill = Some(Color("#00000000".to_string()));
    } else if let Some(solid) = sp_pr.child("solidFill") {
        if let Some(resolved) = resolve_first_color_child(solid, cx.theme) {
            fill = Some(resolved);
        } else if solid.child("schemeClr").is_some() {
            cx.tracker.report_skip(
                SkipKind::SchemeColor,
                "Scheme colour replaced with default fill #D9D9D9",
            );
            fill = Some(Color("#D9D9D9".to_string()));
        } else {
            fill = Some(Color("#D9D9D9".to_string()));
        }
    } else if let Some(grad) = sp_pr.child("gradFill") {
        fill_style = extract_gradient_fill(grad, cx.theme);
        if fill_style.is_some() {
            fill = Some(Color("#D9D9D9".to_string()));
        } else {
            cx.tracker.report_skip(
                SkipKind::UnsupportedFill,
                "Gradient fill had fewer than two stops and was replaced with the default fill",
            );
            fill = Some(Color("#D9D9D9".to_string()));
        }
    } else if let Some(blip_fill) = sp_pr.child("blipFill") {
        fill_style =
            extract_picture_fill(blip_fill, cx).map(|(src, mode, tile_scale)| FillStyle::Picture {
                src,
                mode,
                tile_scale,
            });
        fill = Some(Color("#D9D9D9".to_string()));
        if fill_style.is_none() {
            cx.tracker.report_skip(
                SkipKind::UnsupportedFill,
                "Picture fill could not be read; replaced with the default fill",
            );
        }
    } else if let Some(patt) = sp_pr.child("pattFill") {
        let fg = patt
            .child("fgClr")
            .and_then(|n| resolve_first_color_child(n, cx.theme))
            .unwrap_or_else(|| Color("#000000".to_string()));
        let bg = patt
            .child("bgClr")
            .and_then(|n| resolve_first_color_child(n, cx.theme))
            .unwrap_or_else(|| Color("#FFFFFF".to_string()));
        let preset = patt.attr("prst").unwrap_or("pct50").to_string();
        let weight = match preset.as_str() {
            "pct50" | "smCheck" | "lgCheck" => 0.50,
            "pct25" | "ltUpDiag" | "ltDnDiag" | "dashVert" | "dashHorz" => 0.25,
            "wdUpDiag" | "wdDnDiag" | "cross" | "diagCross" | "trellis" => 0.40,
            "dotGrid" | "pct20" | "pct10" => 0.20,
            _ => 0.35,
        };
        fill = Some(blend_hex_colors(&bg.0, &fg.0, weight));
        fill_style = Some(FillStyle::Pattern { preset, fg, bg });
    } else if let Some(fallback_fill) = &shape_style.fill_color {
        fill = Some(fallback_fill.clone());
    }

    let mut outline = extract_outline(sp_pr, *cx.layout, cx.theme);
    if sp_pr.child("ln").is_none()
        && let Some(ln_color) = &shape_style.ln_color
    {
        outline = Some(default_outline(ln_color.clone()));
    }
    let (shadow, glow) = extract_effects(sp_pr, *cx.layout, cx.theme);
    let (soft_edge, reflection) = extract_picture_effects(sp_pr, *cx.layout);
    let effect_3d = extract_effect_3d(sp_pr, *cx.layout, cx.theme);

    ExtractedShape {
        kind,
        fill,
        fill_style,
        outline,
        adjust,
        is_custom,
        shadow,
        glow,
        soft_edge,
        reflection,
        effect_3d,
    }
}

fn has_adjustment_value(av: Option<&XmlNode>) -> bool {
    av.is_some_and(|av| av.children_named("gd").next().is_some())
}

fn formula_value(node: &XmlNode) -> Option<f64> {
    let formula = node.attr("fmla")?.trim();
    let value = formula.strip_prefix("val")?.trim();
    value.parse::<f64>().ok()
}

fn guide_value(av: &XmlNode, name: &str) -> Option<f64> {
    av.children_named("gd")
        .find(|gd| gd.attr("name") == Some(name))
        .and_then(formula_value)
}

fn guide_or(av: &XmlNode, name: &str, fallback: f64) -> f64 {
    guide_value(av, name).unwrap_or(fallback)
}

fn fraction(value: f64) -> f32 {
    #[allow(clippy::cast_possible_truncation)]
    let value = (value / 100_000.0) as f32;
    value
}

fn degrees(value: f64) -> f32 {
    #[allow(clippy::cast_possible_truncation)]
    let value = (value / 60_000.0 * std::f64::consts::PI / 180.0) as f32;
    value
}

/// Map a preset's `a:avLst` to CourseCraft adjustment values.
///
/// The units differ per preset: most are 1/100000 of `min(w, h)`, star inner
/// radii are 1/50000 of the outer radius, and angles are 60000ths of a degree.
/// Unknown presets and presets with no guides fall back to the defaults.
pub(crate) fn map_adjust(kind: ShapeKind, preset: &str, av: Option<&XmlNode>) -> Vec<f32> {
    let Some(av) = av else {
        return Vec::new();
    };
    if !has_adjustment_value(Some(av)) {
        return Vec::new();
    }
    let value = |name: &str, fallback: f64| guide_or(av, name, fallback);
    let raw: Vec<f32> = match preset {
        "roundRect" | "snip1Rect" | "round1Rect" => vec![fraction(value("adj", 16667.0))],
        "triangle" => vec![fraction(value("adj", 50000.0))],
        "snip2SameRect" | "snip2DiagRect" | "snipRoundRect" | "round2SameRect"
        | "round2DiagRect" => vec![
            fraction(value("adj1", 16667.0)),
            fraction(value("adj2", 16667.0)),
        ],
        "parallelogram" | "trapezoid" | "hexagon" | "octagon" | "plus" => {
            vec![fraction(value("adj", 25000.0))]
        }
        "rightArrow" | "leftArrow" | "upArrow" | "downArrow" | "leftRightArrow" | "upDownArrow" => {
            vec![
                fraction(value("adj1", 50000.0)),
                fraction(value("adj2", 50000.0)) * 0.5,
            ]
        }
        "homePlate" | "chevron" => vec![fraction(value("adj", 50000.0))],
        "wedgeRectCallout" | "wedgeRoundRectCallout" | "wedgeEllipseCallout" => vec![
            0.5 + fraction(value("adj1", -20833.0)),
            0.5 + fraction(value("adj2", 62500.0)),
        ],
        "callout1" | "borderCallout1" | "accentCallout1" | "accentBorderCallout1" => vec![
            0.5 + fraction(value("adj1", -12500.0)),
            0.5 + fraction(value("adj2", 93750.0)),
        ],
        "callout2" | "borderCallout2" | "accentCallout2" | "accentBorderCallout2" => vec![
            0.5 + fraction(value("adj1", -12500.0)),
            0.5 + fraction(value("adj2", 62500.0)),
            0.5 + fraction(value("adj3", -12500.0)),
            0.5 + fraction(value("adj4", 93750.0)),
        ],
        "callout3" | "borderCallout3" | "accentCallout3" | "accentBorderCallout3" => vec![
            0.5 + fraction(value("adj1", -12500.0)),
            0.5 + fraction(value("adj2", 62500.0)),
            0.5 + fraction(value("adj3", -12500.0)),
            0.5 + fraction(value("adj4", 62500.0)),
            0.5 + fraction(value("adj5", -12500.0)),
            0.5 + fraction(value("adj6", 93750.0)),
        ],
        "donut" | "frame" | "bevel" | "foldedCorner" | "can" | "cube" | "leftBracket"
        | "rightBracket" | "leftBrace" | "rightBrace" => {
            vec![fraction(value("adj", 25000.0))]
        }
        "star4" | "star5" | "star6" | "star7" | "star8" | "star10" | "star12" | "star16" => {
            let ratio = value("adj", 50000.0) / 50_000.0;
            #[allow(clippy::cast_possible_truncation)]
            let ratio = ratio as f32;
            vec![ratio]
        }
        "pie" | "chord" => vec![
            degrees(value("adj1", 0.0)),
            degrees(value("adj2", 16_200_000.0)),
        ],
        "arc" => vec![
            degrees(value("adj1", 16_200_000.0)),
            degrees(value("adj2", 0.0)),
        ],
        "blockArc" => vec![
            fraction(value("adj3", 25000.0)),
            degrees(value("adj1", 10_800_000.0)),
            degrees(value("adj2", 0.0)),
        ],
        _ => return Vec::new(),
    };
    // A callout's wedge is wound from start to end, so keep the end ahead.
    let mut raw = raw;
    if matches!(preset, "pie" | "chord" | "arc")
        && let (Some(start), Some(end)) = (raw.first().copied(), raw.get_mut(1))
        && start.is_finite()
        && end.is_finite()
        && *end < start
    {
        *end += ((start - *end) / std::f32::consts::TAU).ceil() * std::f32::consts::TAU;
    } else if preset == "blockArc"
        && let (Some(start), Some(end)) = (raw.get(1).copied(), raw.get_mut(2))
        && start.is_finite()
        && end.is_finite()
        && *end < start
    {
        *end += ((start - *end) / std::f32::consts::TAU).ceil() * std::f32::consts::TAU;
    }
    coursecraft_course::clamp_adjust(kind, &raw)
}

/// Read `<a:ln>` into an [`Outline`]. A missing line, `<a:noFill/>` inside it, or
/// an empty `<a:ln>` that sets neither a colour nor a width means no outline. Widths are EMU, converted to slide pixels (96 dpi).
pub(crate) fn extract_outline(
    sp_pr: &XmlNode,
    layout: SlideLayout,
    theme: &ThemePalette,
) -> Option<Outline> {
    let ln = sp_pr.child("ln")?;
    if ln.child("noFill").is_some() {
        return None;
    }
    if ln.child("solidFill").is_none() && ln.attr("w").is_none() {
        return None;
    }
    let color = resolve_solid_fill(ln, theme).unwrap_or_else(|| Color("#000000".to_string()));
    // PowerPoint stores line width in EMU; `layout.scale` converts EMU to the
    // 1280x720 slide pixels every other frame measurement uses.
    let width = ln
        .attr("w")
        .and_then(|w| w.trim().parse::<f64>().ok())
        .filter(|w| w.is_finite() && *w >= 0.0)
        .map_or(1.0, |emu| (emu * layout.scale) as f32)
        .clamp(0.0, 50.0);
    let (dash, dash_pattern) = extract_dash_from_ln(ln);
    let (join, miter_limit) = extract_join_from_ln(ln);
    Some(Outline {
        color,
        width,
        dash,
        dash_pattern,
        join,
        miter_limit,
    })
}

/// PowerPoint's default miter limit (`<a:miter lim="800000"/>` = 800% = 8.0).
const DEFAULT_PPTX_MITER_LIMIT: f32 = 8.0;

pub(crate) fn extract_join_from_ln(ln: &XmlNode) -> (LineJoin, Option<f32>) {
    if ln.child("round").is_some() {
        return (LineJoin::Round, None);
    }
    if ln.child("bevel").is_some() {
        return (LineJoin::Bevel, None);
    }
    if let Some(miter) = ln.child("miter") {
        let limit = miter
            .attr("lim")
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|pct| (pct / 100_000.0) as f32)
            .filter(|lim| (*lim - DEFAULT_PPTX_MITER_LIMIT).abs() > 1e-4 && *lim <= 100.0);
        return (LineJoin::Miter, limit);
    }
    (LineJoin::Miter, None)
}

fn parse_ooxml_dash_pct(raw: &str) -> Option<f32> {
    let trimmed = raw.trim();
    let mult = if let Some(pct) = trimmed.strip_suffix('%') {
        pct.trim().parse::<f32>().ok()? / 100.0
    } else {
        trimmed.parse::<f32>().ok()? / 100_000.0
    };
    (mult.is_finite() && mult > 0.0).then(|| mult.clamp(0.1, 100.0))
}

pub(crate) fn extract_dash_from_ln(ln: &XmlNode) -> (DashStyle, Option<Vec<f32>>) {
    if let Some(cust) = ln.child("custDash") {
        let mut pattern = Vec::new();
        for ds in cust.children_named("ds") {
            let d = ds.attr("d").and_then(parse_ooxml_dash_pct);
            let sp = ds.attr("sp").and_then(parse_ooxml_dash_pct);
            if let (Some(d), Some(sp)) = (d, sp) {
                pattern.push(d);
                pattern.push(sp);
                if pattern.len() >= 32 {
                    break;
                }
            }
        }
        if !pattern.is_empty() {
            return (DashStyle::Custom, Some(pattern));
        }
    }
    map_dash_style(ln.child("prstDash").and_then(|dash| dash.attr("val")))
}

fn map_dash_style(val: Option<&str>) -> (DashStyle, Option<Vec<f32>>) {
    match val {
        Some("dash") => (DashStyle::Dash, None),
        Some("sysDash") => (DashStyle::Dash, Some(vec![3.0, 1.0])),
        Some("lgDash") => (DashStyle::Dash, Some(vec![8.0, 3.0])),
        Some("dot") => (DashStyle::Dot, None),
        Some("sysDot") => (DashStyle::Dot, Some(vec![1.0, 1.0])),
        Some("dashDot") => (DashStyle::DashDot, None),
        Some("sysDashDot") => (DashStyle::DashDot, Some(vec![3.0, 1.0, 1.0, 1.0])),
        Some("lgDashDot") => (DashStyle::DashDot, Some(vec![8.0, 3.0, 1.0, 3.0])),
        Some("dashDotDot" | "sysDashDotDot") => {
            (DashStyle::DashDot, Some(vec![3.0, 1.0, 1.0, 1.0, 1.0, 1.0]))
        }
        Some("lgDashDotDot") => (DashStyle::DashDot, Some(vec![8.0, 3.0, 1.0, 3.0, 1.0, 3.0])),
        _ => (DashStyle::Solid, None),
    }
}
