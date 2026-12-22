//! Timing and motion (catalog page `timeline.md`): when an object shows on its slide's
//! timeline, its entrance and exit effects, and its motion paths.

use std::collections::HashMap;

use serde_json::{Map, Value, json};

use super::context::Ctx;
use super::objects::{PendingTrigger, SlideCx, ltrb};
use super::values::{elements, f, first_child, flag, g, guid, ms, num, num_f32};
use coursecraft_course::Point;

use crate::NoteKind;
use crate::model::{CondLst, Data, DataAction, DataEvent, Duration, Element, Item, Other};
use crate::xml::iso_duration_ms;

/// A motion path waiting for its target object.
pub(crate) struct PendingPath {
    /// The surface the path sits on (`None` for the base layer), so its target
    /// resolves to that surface's copy when several layers share a layout.
    pub(crate) layer: Option<usize>,
    pub(crate) target_guid: String,
    pub(crate) path_guid: String,
    pub(crate) value: Value,
    /// A reversed straight path: the object starts at `offset` and arrives where it
    /// sits. Such a path started with its object can become part of the entrance.
    pub(crate) arrive: Option<Arrival>,
}

/// A reversed straight path, as [`fold_arrival`] needs it.
#[derive(Clone, Copy)]
pub(crate) struct Arrival {
    /// Where the object starts, relative to where it sits.
    pub(crate) offset: (f32, f32),
    pub(crate) duration_ms: u32,
    pub(crate) easing: &'static str,
}

/// A nested group's entrance and exit play on the members that have none of their
/// own, from the nearest group up the tree that has one. The outermost group is a
/// CourseCraft group record that plays its own animation, so the walk stops below it.
/// A group is shown when its first member starts (its own timing context is not kept
/// up to date), so the members keep their own timing.
pub(crate) fn inherit_group_animation(
    cx: &mut Ctx<'_>,
    scx: &SlideCx<'_>,
    el: &Item,
    groups: &HashMap<&str, &Item>,
    obj: &mut Value,
) {
    let Value::Object(obj) = obj else { return };
    for (key, field) in [("entr", "entrance"), ("exit", "exit")] {
        if obj.contains_key(field) {
            continue;
        }
        let mut parent = guid(el, "parentG");
        // Bounded walk: a malformed file may loop its parents.
        for _ in 0..32 {
            let Some(group) = parent.and_then(|g| groups.get(g)) else {
                break;
            };
            // The outermost group animates as a whole.
            if guid(group, "parentG").is_none_or(|p| !groups.contains_key(p)) {
                break;
            }
            if let Some(a) = group
                .child("animEffect")
                .and_then(|a| a.child(key))
                .and_then(first_child)
            {
                let mut anim = animation(cx, scx, a);
                // A by-paragraph entrance inherited from the group plays the
                // member's paragraphs, as one inherited from a placeholder does.
                if key == "entr"
                    && a.attr("lvl").is_some_and(|l| l.starts_with("txt"))
                    && let Value::Object(m) = &mut anim
                {
                    m.insert("sequence".into(), json!("by_paragraph"));
                    let starts = paragraph_starts(el);
                    if starts.windows(2).any(|w| w[0] != w[1])
                        && let Some(&first) = starts.iter().min()
                    {
                        let offsets: Vec<u32> =
                            starts.iter().map(|s| s.saturating_sub(first)).collect();
                        m.insert("paragraph_starts_ms".into(), json!(offsets));
                    }
                    if let Some(first) = paragraph_start(el)
                        && first > 0
                    {
                        let t = obj.entry("timing").or_insert_with(|| json!({}));
                        if let Value::Object(tm) = t {
                            tm.insert("start_ms".into(), json!(first));
                        }
                    } else if let Some(first) = paragraph_start(el)
                        && first == 0
                        && let Some(Value::Object(tm)) = obj.get_mut("timing")
                    {
                        tm.remove("start_ms");
                    }
                }
                obj.insert(field.into(), anim);
                break;
            }
            parent = guid(group, "parentG");
        }
    }
}

/// The earliest paragraph start (`parLst › p › tmCtxLst › paraTmCtx@start`), ms on
/// the slide's timeline.
pub(crate) fn paragraph_start(el: &Item) -> Option<u32> {
    el.child("parLst")?
        .children("p")
        .take(1000)
        .filter_map(|p| p.child("tmCtxLst").and_then(first_child))
        .filter_map(|c| ms(c, "start"))
        .min()
}

/// Each paragraph's start (`paraTmCtx@start`, ms on the slide's timeline), in reading
/// order (`p@start` is the paragraph's first character). Paragraphs without a time
/// are left out.
pub(crate) fn paragraph_starts(el: &Item) -> Vec<u32> {
    let Some(list) = el.child("parLst") else {
        return Vec::new();
    };
    let mut ps: Vec<(u64, u32)> = list
        .children("p")
        .take(2_000)
        .filter_map(|p| {
            let at = p
                .attr("start")
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
            let start = p.child("tmCtxLst").and_then(first_child)?;
            Some((at, ms(start, "start")?))
        })
        .collect();
    ps.sort_by_key(|(at, _)| *at);
    ps.into_iter().map(|(_, start)| start).collect()
}

/// When the object shows on its timeline: `start`, and an end unless it stays to the end.
pub(crate) fn timing(el: &Item) -> Option<Value> {
    let ctx = el.child("tmCtxLst").and_then(first_child)?;
    let start = ms(ctx, "start").unwrap_or(0);
    let dur = ms(ctx, "dur").unwrap_or(0);
    let stays = flag(ctx, "untilEnd").unwrap_or(true) || flag(ctx, "alwysShw").unwrap_or(false);
    let mut t = Map::new();
    if start > 0 {
        t.insert("start_ms".into(), json!(start));
    }
    if !stays && dur > 0 {
        t.insert("end_ms".into(), json!(start.saturating_add(dur)));
    }
    (!t.is_empty()).then_some(Value::Object(t))
}

pub(crate) fn animation(cx: &mut Ctx<'_>, scx: &SlideCx<'_>, effect: &Item) -> Value {
    let (value, unknown) = effect_animation(effect);
    if let Some(other) = unknown {
        cx.report.note(
            Some(scx.slide_no),
            NoteKind::Animation,
            format!("{other} effect played as fade"),
        );
    }
    value
}

/// An entrance or exit effect as a CourseCraft `Animation`, and the source kind when it
/// has no equivalent (it plays as a fade).
fn effect_animation(effect: &Item) -> (Value, Option<&str>) {
    let mut unknown = None;
    // `dir` is often `none` while `wd` holds the wipe's side.
    let dir = ["wd", "dir"]
        .iter()
        .find_map(|k| effect.attr(k).and_then(side));
    // A fade with a direction comes in from off the slide on that side while it
    // fades (the published player tweens both, the move easing out): a fly in.
    let directed_fade = effect.local() == "fade" && dir.is_some();
    // Grow and wheel with a side also fly in from off the slide on that side, the
    // move easing out (the published player tweens the position as for a fade).
    let arrives = matches!(effect.local(), "growShrink" | "wheel")
        && matches!(dir, Some("left" | "right" | "top" | "bottom"));
    let (id, takes_side) = match effect.local() {
        "fade" if directed_fade => ("fly_in", true),
        "fade" => ("fade", false),
        "fly" => ("fly_in", true),
        "float" => ("rise", false),
        "growShrink" => ("grow", arrives),
        "wipe" => ("wipe", true),
        "split" => ("split", false),
        "wheel" => ("wheel", arrives),
        "zoom" => ("zoom", false),
        "spin" => ("spin", false),
        "spinGrow" => ("spin_grow", false),
        "swivel" => ("swivel", false),
        "bounce" => ("bounce", false),
        "shpMask" => ("shape", false),
        other => {
            unknown = Some(other);
            ("fade", false)
        }
    };
    let mut e = Map::new();
    e.insert("type".into(), json!(id));
    if takes_side && let Some(side) = dir {
        e.insert("from".into(), json!(side));
    }
    if id == "shape" {
        let shape = match effect.attr("mask") {
            Some("box") => "box",
            Some("diamond") => "diamond",
            Some("plus") => "plus",
            _ => "circle",
        };
        e.insert("shape".into(), json!(shape));
        let inout = if effect.attr("maskDir") == Some("in") {
            "in"
        } else {
            "out"
        };
        e.insert("inout".into(), json!(inout));
    }
    if id == "wheel" {
        // `amt`: how many spokes sweep at once.
        let spokes = match effect.attr("amt") {
            Some("two") => 2,
            Some("three") => 3,
            Some("four") => 4,
            Some("eight") => 8,
            _ => 1,
        };
        e.insert("spokes".into(), json!(spokes));
    }
    if id.starts_with("spin") {
        // `amt`: how far it turns. Only clockwise turns are kept.
        let turn = match effect.attr("amt") {
            Some("quarter") => 90,
            Some("half") => 180,
            Some("two") => 720,
            _ => 360,
        };
        e.insert("turn".into(), json!(turn));
    }
    let duration = effect
        .attr("dur")
        .and_then(iso_duration_ms)
        .unwrap_or(500)
        .clamp(1, 60_000);
    let easing = if directed_fade || arrives {
        "ease_out"
    } else {
        easing(effect)
    };
    (
        json!({ "effect": e, "duration_ms": duration, "easing": easing }),
        unknown,
    )
}

fn side(code: &str) -> Option<&'static str> {
    Some(match code {
        "t" => "top",
        "b" => "bottom",
        "l" => "left",
        "r" => "right",
        "tl" => "top_left",
        "tr" => "top_right",
        "bl" => "bottom_left",
        "br" => "bottom_right",
        _ => return None,
    })
}

/// An emphasis animation (`emphAnims` child) as a CourseCraft `Emphasis`, or the
/// source kind when there is no equivalent. `@amt` (low, medium, high) picks the
/// stronger effect for a high pulse; `@eas` is the easing direction.
pub(crate) fn emphasis(el: &Item) -> Result<Value, String> {
    let amount = el.attr("amt").unwrap_or("medium");
    let id = match el.local() {
        "pulseEmphasisAnimation" if amount == "high" => "grow_shrink",
        "pulseEmphasisAnimation" => "pulse",
        "flashEmphasisAnimation" => "blink",
        other => return Err(other.to_owned()),
    };
    let duration = el
        .attr("dur")
        .and_then(iso_duration_ms)
        .unwrap_or(1000)
        .clamp(1, 60_000);
    let easing = match el.attr("eas") {
        Some("in") => "ease_in",
        Some("inOut" | "both") => "ease_in_out",
        Some("none" | "lin") => "linear",
        _ => "ease_out",
    };
    Ok(json!({ "effect": { "type": id }, "duration_ms": duration, "easing": easing }))
}

pub(crate) fn easing(el: &Item) -> &'static str {
    match (el.attr("easingType"), el.attr("easingDir")) {
        (Some("lin") | None, _) | (_, Some("none")) => "linear",
        (_, Some("in")) => "ease_in",
        (_, Some("inOut" | "both")) => "ease_in_out",
        _ => "ease_out",
    }
}

pub(crate) fn is_motion_path(name: &str) -> bool {
    matches!(
        name,
        "linePath" | "arcPath" | "turnPath" | "customPath" | "shapePath"
    )
}

/// A motion path on its target: a straight `linePath` becomes a two-point path
/// (reversed by swapping its points, so it can fold into the entrance); curved, turning,
/// freeform and circle paths keep their geometry ([`path_geometry`]). Arc paths, other
/// shape paths and rotated paths are reported.
pub(crate) fn motion_path(
    cx: &mut Ctx<'_>,
    scx: &mut SlideCx<'_>,
    layer: Option<usize>,
    el: &Item,
) {
    let (Some(target), Some(path)) = (guid(el, "shapeG"), guid(el, "g")) else {
        return;
    };
    let duration = el
        .attr("aniDur")
        .and_then(iso_duration_ms)
        .unwrap_or(1000)
        .clamp(1, 60_000);
    if el.local() != "linePath" {
        let (points, controls) = match path_geometry(el) {
            Ok(geometry) => geometry,
            Err(why) => {
                cx.report
                    .note(Some(scx.slide_no), NoteKind::MotionPath, why);
                return;
            }
        };
        let value = path_value(el, json!(points), &controls, duration, true);
        scx.pending_paths.push(PendingPath {
            layer,
            target_guid: target.to_string(),
            path_guid: path.to_string(),
            value,
            arrive: None,
        });
        return;
    }
    // `loc` holds the path's two ends measured from the place where the object sits:
    // it runs from left, top to right, bottom, so one that ends at zero brings the
    // object back home. With a relative start only its length counts.
    let (l, t, r, b) = ltrb(el);
    let (from, to) = if flag(el, "relativeStart") == Some(true) {
        ((0.0, 0.0), (r - l, b - t))
    } else {
        ((l, t), (r, b))
    };
    // A reversed path runs from its far end back, so one that starts at zero lets the
    // object arrive at its authored place.
    let reversed = flag(el, "reverse") == Some(true);
    let (from, to) = if reversed { (to, from) } else { (from, to) };
    let points = json!([{ "x": from.0, "y": from.1 }, { "x": to.0, "y": to.1 }]);
    let value = path_value(el, points, &[], duration, false);
    // A path that comes back cannot stand in for an entrance.
    let arrives = reversed && to == (0.0, 0.0) && flag(el, "autoReverse") != Some(true);
    let arrive = arrives.then_some(Arrival {
        offset: from,
        duration_ms: duration,
        easing: easing(el),
    });
    scx.pending_paths.push(PendingPath {
        layer,
        target_guid: target.to_string(),
        path_guid: path.to_string(),
        value,
        arrive,
    });
}

/// A motion path's JSON: `points` (relative to the first; [`place_absolute`] moves an
/// absolute path onto its object later), `controls` when a segment is curved, timing,
/// `relative` from `relativeStart`, and `orient` / `auto_reverse` (and `reverse` when
/// `reverse_flag`: a line path reverses by swapping its points instead).
fn path_value(
    el: &Item,
    points: Value,
    controls: &[Option<[Point; 2]>],
    duration: u32,
    reverse_flag: bool,
) -> Value {
    let mut value = Map::new();
    value.insert("points".into(), points);
    if controls.iter().any(Option::is_some) {
        value.insert("controls".into(), json!(controls));
    }
    value.insert("duration_ms".into(), json!(duration));
    value.insert("easing".into(), json!(easing(el)));
    value.insert(
        "relative".into(),
        json!(flag(el, "relativeStart") != Some(false)),
    );
    for (attr, key) in [
        ("orientShape", "orient"),
        ("reverse", "reverse"),
        ("autoReverse", "auto_reverse"),
    ] {
        if (reverse_flag || key != "reverse") && flag(el, attr) == Some(true) {
            value.insert(key.into(), json!(true));
        }
    }
    Value::Object(value)
}

/// Per segment of a path, the cubic Bézier's two control points (`None`: straight).
type Controls = Vec<Option<[Point; 2]>>;

/// `.story` path points read, at most.
const MAX_PATH_POINTS_READ: usize = 10_000;
/// Anchors a path keeps (the model's limit).
const MAX_PATH_ANCHORS: usize = 100;
/// The farthest a path coordinate may sit (the model's limit).
const MAX_PATH_COORD: f32 = 100_000.0;
/// A quarter ellipse as a cubic Bézier: how far along the tangent its controls sit.
const QUARTER_K: f32 = 0.5523;

/// The anchors and per-segment controls of a curved, turning, freeform or circle path,
/// made relative to its first anchor. `Err` names why the path is left out (the note).
pub(crate) fn path_geometry(el: &Item) -> Result<(Vec<Point>, Controls), &'static str> {
    let kind = el.local();
    if kind == "arcPath" {
        return Err("arcPath path");
    }
    if num(el, "rot").is_some_and(|r| r != -1.0 && r != 0.0) {
        return Err("rotated motion path");
    }
    let (l, t, r, b) = ltrb(el);
    let (dx, dy) = (r - l, b - t);
    let at = |x: f32, y: f32| Point { x, y };
    let (points, controls) = match kind {
        "customPath" => {
            let pts: Vec<Point> = el
                .child("pts")
                .map(|pts| {
                    pts.children("pt")
                        .take(MAX_PATH_POINTS_READ)
                        .filter_map(|pt| {
                            let (px, py) = (num_f32(pt, "x")?, num_f32(pt, "y")?);
                            Some(at(l + px * dx, t + py * dy))
                        })
                        .collect()
                })
                .unwrap_or_default();
            if pts.len() < 2 {
                return Err("customPath without two points");
            }
            let pts = thin(pts, MAX_PATH_ANCHORS);
            let controls = if el.attr("pathType") == Some("curve") {
                catmull_rom(&pts)
            } else {
                Vec::new()
            };
            (pts, controls)
        }
        "turnPath" => {
            let k = QUARTER_K;
            let c = match el.attr("dir") {
                // Leaves horizontally, ends vertical.
                Some("d" | "u") => [at(l + k * dx, t), at(r, b - k * dy)],
                // Leaves vertically, ends horizontal.
                Some("l" | "r") => [at(l, t + k * dy), at(r - k * dx, b)],
                _ => return Err("turnPath with an unknown direction"),
            };
            (vec![at(l, t), at(r, b)], vec![Some(c)])
        }
        "shapePath" => {
            if el.attr("shapeType") != Some("cir") {
                return Err("shapePath other than a circle");
            }
            let (cx, cy) = (l + dx / 2.0, t + dy / 2.0);
            let (kx, ky) = (QUARTER_K * dx / 2.0, QUARTER_K * dy / 2.0);
            let (top, right, bottom, left) = (at(cx, t), at(r, cy), at(cx, b), at(l, cy));
            // Clockwise from the top centre.
            let controls = vec![
                Some([at(cx + kx, t), at(r, cy - ky)]),
                Some([at(r, cy + ky), at(cx + kx, b)]),
                Some([at(cx - kx, b), at(l, cy + ky)]),
                Some([at(l, cy - ky), at(cx - kx, t)]),
            ];
            (vec![top, right, bottom, left, top], controls)
        }
        _ => return Err("motion path of an unknown kind"),
    };
    let Some(&first) = points.first() else {
        return Err("motion path without points");
    };
    let rel = |p: Point| at(clamp_coord(p.x - first.x), clamp_coord(p.y - first.y));
    Ok((
        points.into_iter().map(rel).collect(),
        controls
            .into_iter()
            .map(|c| c.map(|[a, b]| [rel(a), rel(b)]))
            .collect(),
    ))
}

fn clamp_coord(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(-MAX_PATH_COORD, MAX_PATH_COORD)
    } else {
        0.0
    }
}

/// A smooth curve through `points` (Catmull-Rom, tension ½) as cubic Bézier controls, one
/// pair per segment: Pᵢ + (Pᵢ₊₁ − Pᵢ₋₁)/6 and Pᵢ₊₁ − (Pᵢ₊₂ − Pᵢ)/6, the end points repeated.
pub(crate) fn catmull_rom(points: &[Point]) -> Controls {
    let get = |i: usize| points.get(i).or(points.last()).copied();
    (0..points.len().saturating_sub(1))
        .filter_map(|i| {
            let p0 = get(i.saturating_sub(1))?;
            let p1 = get(i)?;
            let p2 = get(i + 1)?;
            let p3 = get(i + 2)?;
            Some(Some([
                Point {
                    x: p1.x + (p2.x - p0.x) / 6.0,
                    y: p1.y + (p2.y - p0.y) / 6.0,
                },
                Point {
                    x: p2.x - (p3.x - p1.x) / 6.0,
                    y: p2.y - (p3.y - p1.y) / 6.0,
                },
            ]))
        })
        .collect()
}

/// At most `max` of `points`, evenly spaced, the first and last kept.
pub(crate) fn thin(points: Vec<Point>, max: usize) -> Vec<Point> {
    if points.len() <= max || max < 2 {
        return points;
    }
    let last = points.len() - 1;
    (0..max)
        .filter_map(|i| points.get(i * last / (max - 1)).copied())
        .collect()
}

/// Move an absolute path (`relative: false`, points measured from the object's place)
/// onto the object's frame origin.
fn place_absolute(value: &mut Value, origin: (f64, f64)) {
    if value.get("relative").and_then(Value::as_bool) != Some(false) {
        return;
    }
    let shift = |p: &mut Value| {
        if let Value::Object(p) = p {
            for (key, by) in [("x", origin.0), ("y", origin.1)] {
                let v = p.get(key).and_then(Value::as_f64).unwrap_or(0.0) + by;
                let v = if v.is_finite() {
                    v.clamp(-f64::from(MAX_PATH_COORD), f64::from(MAX_PATH_COORD))
                } else {
                    0.0
                };
                p.insert(key.into(), json!(v));
            }
        }
    };
    if let Some(Value::Array(points)) = value.get_mut("points") {
        points.iter_mut().for_each(shift);
    }
    if let Some(Value::Array(controls)) = value.get_mut("controls") {
        for pair in controls {
            if let Value::Array(pair) = pair {
                pair.iter_mut().for_each(shift);
            }
        }
    }
}

/// Attach motion paths to the objects they move, once every object has an id.
pub(crate) fn attach_paths(
    cx: &mut Ctx<'_>,
    scx: &mut SlideCx<'_>,
    surfaces: &mut [&mut Vec<Value>],
) {
    for p in std::mem::take(&mut scx.pending_paths) {
        let Some(obj_id) = scx.scoped_id(p.layer, &p.target_guid).cloned() else {
            cx.report.note(
                Some(scx.slide_no),
                NoteKind::MotionPath,
                "path on an object that was not imported",
            );
            continue;
        };
        // A path on a group: a group record has no paths, only its entrance.
        if let Some(i) = scx
            .groups
            .iter()
            .position(|g| g.get("id").and_then(Value::as_str) == Some(obj_id.as_str()))
        {
            let folded = p.arrive.is_some_and(|arrival| {
                starter_trigger(scx, &obj_id, &p.target_guid, &p.path_guid).is_some_and(|t| {
                    scx.groups
                        .get_mut(i)
                        .is_some_and(|g| fold_arrival(g, arrival))
                        .then(|| scx.triggers.remove(t))
                        .is_some()
                })
            });
            if !folded {
                cx.report
                    .note(Some(scx.slide_no), NoteKind::MotionPath, "path on a group");
            }
            continue;
        }
        let Some(obj) = surfaces
            .iter_mut()
            .flat_map(|s| s.iter_mut())
            .find(|o| o.get("id").and_then(Value::as_str) == Some(obj_id.as_str()))
        else {
            continue;
        };
        if let Some(arrival) = p.arrive
            && let Some(i) = starter_trigger(scx, &obj_id, &p.target_guid, &p.path_guid)
            && fold_arrival(obj, arrival)
        {
            scx.triggers.remove(i);
            continue;
        }
        let path_id = scx.new_id("path", None);
        let mut value = p.value;
        let origin = |key: &str| {
            obj.get("frame")
                .and_then(|f| f.get(key))
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
        };
        place_absolute(&mut value, (origin("x"), origin("y")));
        if let Value::Object(m) = &mut value {
            m.insert("id".into(), json!(path_id));
        }
        if let Value::Object(o) = obj {
            match o.get_mut("motion_paths") {
                Some(Value::Array(list)) => list.push(value),
                _ => {
                    o.insert("motion_paths".into(), json!([value]));
                }
            }
        }
        scx.paths
            .insert((p.layer, p.path_guid.clone()), (obj_id, path_id));
    }
}

/// The only trigger that uses path `path_guid`, when it is the object's own "move
/// when my timeline starts" with no delay, condition or other owner. A group's own
/// triggers and the slide's have no owner object: theirs must move the target itself
/// (`other@moveG`).
fn starter_trigger(
    scx: &SlideCx<'_>,
    obj_id: &str,
    target_guid: &str,
    path_guid: &str,
) -> Option<usize> {
    let uses = |t: &PendingTrigger<'_>| {
        t.trig
            .first::<Data>()
            .and_then(|d| d.first::<Other>())
            .and_then(|o| g(&o.motion_path_g))
            == Some(path_guid)
    };
    let mut found = scx.triggers.iter().enumerate().filter(|(_, t)| uses(t));
    let (i, t) = found.next()?;
    if found.next().is_some() {
        return None;
    }
    let data = t.trig.first::<Data>()?;
    let immediate = data
        .first::<Other>()
        .and_then(|o| o.time.as_ref())
        .and_then(Duration::ms)
        .unwrap_or(0)
        == 0;
    let unconditional = t
        .trig
        .first::<CondLst>()
        .is_none_or(|c| elements(&c.children).next().is_none());
    // With no owner, the trigger is a group's own or the slide's. Either moves the target
    // when its timeline starts only if the target is the group itself or starts with
    // the slide.
    let own = match t.owner.as_deref() {
        Some(owner) => owner == obj_id,
        None => {
            let group = scx
                .groups
                .iter()
                .any(|r| r.get("id").and_then(Value::as_str) == Some(obj_id));
            data.first::<Other>().and_then(|o| g(&o.move_g)) == Some(target_guid)
                && (group || scx.starts.get(obj_id).is_none_or(|s| *s == 0))
        }
    };
    (own && data.event == Some(DataEvent::OnStart)
        && data.action == Some(DataAction::Move)
        && f(&data.enabled) != Some(false)
        && immediate
        && unconditional)
        .then_some(i)
}

/// Fold a path that brings the object in as it appears into its entrance, as the
/// published player does: a wipe that also travels is Float & peek in, a fade or no
/// entrance that travels is Float in; either travels the path's length from where it
/// comes (Float & peek revealed from its leading edge). False, leaving the path as it
/// is, for any other entrance, and for a wipe whose paragraphs have starts of their
/// own (the path moves the whole object in while each paragraph wipes in at its time).
/// A folded entrance keeps playing by paragraph, with each paragraph's own start: the
/// published player fades and moves every paragraph in from its start.
fn fold_arrival(obj: &mut Value, a: Arrival) -> bool {
    let entrance = obj.get("entrance");
    let paragraph_starts = entrance.and_then(|e| e.get("paragraph_starts_ms")).cloned();
    let sequence = entrance.and_then(|e| e.get("sequence")).cloned();
    let effect = entrance
        .and_then(|e| e.get("effect"))
        .and_then(|e| e.get("type"))
        .and_then(Value::as_str);
    let (dx, dy) = a.offset;
    let comes_from = if dx.abs() >= dy.abs() {
        if dx < 0.0 { "left" } else { "right" }
    } else if dy < 0.0 {
        "top"
    } else {
        "bottom"
    };
    let id = match effect {
        Some("wipe") if paragraph_starts.is_some() => return false,
        Some("wipe") => "float_peek",
        Some("fade") | None => "float",
        _ => return false,
    };
    let own = entrance
        .and_then(|e| e.get("duration_ms"))
        .and_then(Value::as_u64)
        .and_then(|d| u32::try_from(d).ok())
        .unwrap_or(0);
    let Value::Object(o) = obj else { return false };
    let mut effect = json!({ "type": id, "from": comes_from });
    if let Value::Object(e) = &mut effect {
        let distance = dx.hypot(dy).round();
        let distance = if distance.is_finite() {
            distance.clamp(1.0, 4000.0) as u16
        } else {
            100
        };
        e.insert("distance".into(), json!(distance));
    }
    let mut folded = json!({
        "effect": effect,
        "duration_ms": own.max(a.duration_ms).clamp(1, 60_000),
        "easing": a.easing,
    });
    if let Value::Object(f) = &mut folded {
        if let Some(sequence) = sequence {
            f.insert("sequence".into(), sequence);
        }
        if let Some(starts) = paragraph_starts {
            f.insert("paragraph_starts_ms".into(), starts);
        }
    }
    o.insert("entrance".into(), folded);
    true
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use serde_json::{Value, json};

    use super::{Arrival, effect_animation, fold_arrival};
    use crate::model::parse_document as parse;

    #[test]
    fn a_fade_with_a_path_and_paragraph_starts_floats_every_paragraph_in() {
        // A text box fading in by paragraph while a reversed 112.5 px path brings it
        // in from the right: the published player fades and moves each paragraph in
        // from its own start.
        let mut obj = json!({
            "id": "t",
            "frame": { "x": 100, "y": 100, "w": 400, "h": 200 },
            "entrance": {
                "effect": { "type": "fade" }, "duration_ms": 500, "easing": "linear",
                "sequence": "by_paragraph", "paragraph_starts_ms": [0, 2000]
            }
        });
        let arrival = Arrival {
            offset: (112.5, 0.0),
            duration_ms: 1000,
            easing: "ease_out",
        };
        assert!(fold_arrival(&mut obj, arrival));
        let e = &obj["entrance"];
        assert_eq!(
            e["effect"],
            json!({ "type": "float", "from": "right", "distance": 113 })
        );
        assert_eq!(e["duration_ms"], 1000);
        assert_eq!(e["easing"], "ease_out");
        assert_eq!(e["sequence"], "by_paragraph");
        assert_eq!(e["paragraph_starts_ms"], json!([0, 2000]));
        // It reads back as a valid animation.
        let anim: coursecraft_course::Animation = serde_json::from_value(e.clone()).unwrap();
        assert_eq!(anim.effect.distance(), Some(113));
    }

    #[test]
    fn a_wipe_with_paragraph_starts_keeps_its_path() {
        let mut obj = json!({
            "id": "t",
            "entrance": {
                "effect": { "type": "wipe", "from": "left" }, "duration_ms": 500,
                "easing": "linear", "paragraph_starts_ms": [0, 2000]
            }
        });
        let arrival = Arrival {
            offset: (-80.0, 0.0),
            duration_ms: 1000,
            easing: "ease_out",
        };
        assert!(!fold_arrival(&mut obj, arrival));
        assert_eq!(obj["entrance"]["effect"]["type"], "wipe");
    }

    #[test]
    fn grow_and_wheel_from_a_side_fly_in_from_it() {
        let anim = |xml: &str| {
            let el = parse(xml.as_bytes()).unwrap();
            let (value, unknown) = effect_animation(&el);
            assert_eq!(unknown, None);
            value
        };
        let grow = anim(
            r#"<growShrink dur="PT0.5S" lvl="none" easingDir="none" easingType="lin" dir="l" />"#,
        );
        assert_eq!(grow["effect"], json!({ "type": "grow", "from": "left" }));
        assert_eq!(grow["duration_ms"], 500);
        assert_eq!(grow["easing"], "ease_out");
        let wheel = anim(
            r#"<wheel dur="PT1S" lvl="none" easingDir="none" easingType="lin" dir="l" amt="one" />"#,
        );
        assert_eq!(
            wheel["effect"],
            json!({ "type": "wheel", "from": "left", "spokes": 1 })
        );
        assert_eq!(wheel["easing"], "ease_out");
        // Without a side it grows in place, at its own easing.
        let still = anim(r#"<growShrink dur="PT0.5S" easingDir="none" easingType="lin" />"#);
        assert_eq!(still["effect"], json!({ "type": "grow" }));
        assert_ne!(still["easing"], Value::from("ease_out"));
        let four = anim(r#"<wheel dur="PT1S" amt="four" />"#);
        assert_eq!(four["effect"]["spokes"], 4);
    }
}
