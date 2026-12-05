//! Timing and motion (catalog page `timeline.md`): when an object shows on its slide's
//! timeline, its entrance and exit effects, and its motion paths.

use std::collections::HashMap;

use serde_json::{Map, Value, json};

use super::context::Ctx;
use super::objects::{PendingTrigger, SlideCx, ltrb};
use super::values::{elements, f, first_child, flag, g, guid, ms};
use crate::NoteKind;
use crate::model::{CondLst, Data, DataAction, DataEvent, Duration, Element, Item, Other};
use crate::xml::iso_duration_ms;

/// A motion path waiting for its target object.
pub(crate) struct PendingPath {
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
                obj.insert(field.into(), animation(cx, scx, a));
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
    let (id, takes_side) = match effect.local() {
        "fade" => ("fade", false),
        "fly" => ("fly_in", true),
        "float" => ("rise", false),
        "growShrink" => ("grow", false),
        "wipe" => ("wipe", true),
        "split" => ("split", false),
        "wheel" => ("wheel", false),
        "zoom" => ("zoom", false),
        "spin" => ("spin", false),
        "spinGrow" => ("spin_grow", false),
        "swivel" => ("swivel", false),
        "bounce" => ("bounce", false),
        "shpMask" => ("shape", false),
        other => {
            cx.report.note(
                Some(scx.slide_no),
                NoteKind::Animation,
                format!("{other} effect played as fade"),
            );
            ("fade", false)
        }
    };
    let mut e = Map::new();
    e.insert("type".into(), json!(id));
    // `dir` is often `none` while `wd` holds the wipe's side.
    let dir = ["wd", "dir"]
        .iter()
        .find_map(|k| effect.attr(k).and_then(side));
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
    json!({ "effect": e, "duration_ms": duration, "easing": easing(effect) })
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

/// A straight-line motion path becomes a relative two-point path on its target.
/// Curved and freeform paths are reported: their geometry is not decoded yet.
pub(crate) fn motion_path(cx: &mut Ctx<'_>, scx: &mut SlideCx<'_>, el: &Item) {
    let (Some(target), Some(path)) = (guid(el, "shapeG"), guid(el, "g")) else {
        return;
    };
    if el.local() != "linePath" {
        cx.report.note(
            Some(scx.slide_no),
            NoteKind::MotionPath,
            format!("{} path", el.local()),
        );
        return;
    }
    let (l, t, r, b) = ltrb(el);
    let (dx, dy) = (r - l, b - t);
    let duration = el
        .attr("aniDur")
        .and_then(iso_duration_ms)
        .unwrap_or(1000)
        .clamp(1, 60_000);
    // A reversed path runs from its far end back to where the object sits, so the
    // object arrives at its authored place.
    let reversed = flag(el, "reverse") == Some(true);
    let points = if reversed {
        json!([{ "x": dx, "y": dy }, { "x": 0.0, "y": 0.0 }])
    } else {
        json!([{ "x": 0.0, "y": 0.0 }, { "x": dx, "y": dy }])
    };
    let value = json!({
        "points": points,
        "duration_ms": duration,
        "easing": easing(el),
        "relative": true,
    });
    let arrive = reversed.then_some(Arrival {
        offset: (dx, dy),
        duration_ms: duration,
        easing: easing(el),
    });
    scx.pending_paths.push(PendingPath {
        target_guid: target.to_string(),
        path_guid: path.to_string(),
        value,
        arrive,
    });
}

/// Attach motion paths to the objects they move, once every object has an id.
pub(crate) fn attach_paths(
    cx: &mut Ctx<'_>,
    scx: &mut SlideCx<'_>,
    surfaces: &mut [&mut Vec<Value>],
) {
    for p in std::mem::take(&mut scx.pending_paths) {
        let Some(obj_id) = scx.ids.get(&p.target_guid).cloned() else {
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
        scx.paths.insert(p.path_guid, (obj_id, path_id));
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
/// published player does: a wipe that also travels is Float & peek in (it travels the
/// path's length from where it comes, revealed from its leading edge), a fade or no
/// entrance that travels is Float in. False, leaving the path as it is, for any other
/// entrance.
fn fold_arrival(obj: &mut Value, a: Arrival) -> bool {
    let entrance = obj.get("entrance");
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
    if id == "float_peek"
        && let Value::Object(e) = &mut effect
    {
        let distance = dx.hypot(dy).round();
        let distance = if distance.is_finite() {
            distance.clamp(1.0, 4000.0) as u16
        } else {
            100
        };
        e.insert("distance".into(), json!(distance));
    }
    o.insert(
        "entrance".into(),
        json!({
            "effect": effect,
            "duration_ms": own.max(a.duration_ms).clamp(1, 60_000),
            "easing": a.easing,
        }),
    );
    true
}
