//! Storyline check boxes (`checkBox`): a label the learner clicks, with the box
//! the published player draws at its left from `btnBg`. The label becomes a
//! clear rectangle carrying the text and the check box's states (`checkShapeState`
//! elements, read like any state); the box becomes
//! a shape of its own beside it, whose Selected state draws a check mark. An
//! interactive group joins the two, so a click anywhere toggles Normal and
//! Selected for both, as the player does.
//!
//! A radio button placed freely on the slide (`radio` without `parentG`, the
//! choices of a freeform pick-one question) converts the same way with a round
//! box and a dot. Selecting one clears the others of its button set (`grpId`):
//! the slide gets a click trigger per pair (see `slides::radio_set_triggers`).

use serde_json::{Value, json};

use super::colors::{resolve, to_hex};
use super::context::Ctx;
use super::objects::{SlideCx, fill, follow, join_group, outline, shape_kind, text_insets};
use super::states::state_name;
use super::values::first_child;
use crate::NoteKind;
use crate::model::Item;

/// A radio's default ring width on a 960-wide slide (3 px at 1280).
const RADIO_RING: f64 = 2.25;
/// The box's side and its gap from the label's left edge, at a slide 960 px wide.
const BOX_SIDE: f64 = 15.0;
const BOX_GAP: f64 = 3.0;
/// The check mark's share of the box's side.
const MARK: f64 = 0.6;
/// A radio button's dot, as a share of its circle's diameter.
const DOT: f64 = 0.5;

/// The label: a clear rectangle with the check box's text (`label_kind` for
/// `object`'s dispatch).
pub(crate) fn label_kind(cx: &mut Ctx<'_>, scx: &SlideCx<'_>, el: &Item) -> Value {
    let mut kind = shape_kind(cx, scx, el, "rectangle");
    if let Value::Object(k) = &mut kind {
        k.insert("fill".into(), json!("#00000000"));
        k.remove("outline");
    }
    kind
}

/// The box beside the label `obj`, joined to it in an interactive group. `None`
/// (with a report note) when the label is already in a group.
pub(crate) fn checkbox_box(
    cx: &mut Ctx<'_>,
    scx: &mut SlideCx<'_>,
    el: &Item,
    obj: &mut Value,
) -> Option<Value> {
    if obj.get("group").is_some() {
        cx.report.note(
            Some(scx.slide_no),
            NoteKind::Object,
            format!(
                "{} inside a group",
                if el.local() == "radio" {
                    "radio button"
                } else {
                    "check box"
                }
            ),
        );
        return None;
    }
    // The Normal state's copy carries the box's look; the element's own is empty.
    let normal = el.child("stateLst").and_then(|list| {
        list.elements()
            .take(32)
            .find(|s| state_name(s.attr("name").unwrap_or_default()) == "normal")
            .and_then(|s| s.child("shapeLst"))
            .and_then(first_child)
    });
    // The element's own text bounds can overrun it; its Normal copy's fit.
    // Every state lays its text out like Normal: the states' copies can be stale too.
    if let Some(insets) = normal.and_then(text_insets) {
        if let Some(Value::Object(style)) = obj.pointer_mut("/kind/text/style") {
            style.insert("insets".into(), insets.clone());
        }
        if let Some(Value::Array(states)) = obj.get_mut("states") {
            for st in states {
                if let Some(Value::Object(style)) = st.get_mut("text_style") {
                    style.insert("insets".into(), insets.clone());
                }
            }
        }
    }
    let look = [normal, Some(el)]
        .into_iter()
        .flatten()
        .filter_map(|e| e.child("btnBg"))
        .find(|b| b.child("solidFill").is_some() || b.child("solidLine").is_some());
    let box_fill = match fill(look, scx.palette) {
        Some(Some(c)) => to_hex(c),
        Some(None) => "#00000000".to_string(),
        None => "#FFFFFF".to_string(),
    };
    let mark = look
        .and_then(|b| b.child("foreClr"))
        .and_then(|c| resolve(c.items(), scx.palette))
        .unwrap_or_else(|| scx.palette.text());

    let scale = f64::from(cx.slide_size.0.max(1)) / 960.0;
    let side = BOX_SIDE * scale;
    let at = |key: &str| {
        obj.get("frame")
            .and_then(|f| f.get(key))
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
    };
    let (x, y, h) = (at("x"), at("y"), at("h"));
    let round = |v: f64| (v * 100.0).round() / 100.0;
    // A radio button draws a round box with a dot; a check box a square with a check.
    let radio = el.local() == "radio";
    let (box_shape, mark_shape, mark_share) = if radio {
        ("ellipse", "ellipse", DOT)
    } else {
        ("rectangle", "check_mark", MARK)
    };
    let mut kind = json!({ "type": "shape", "shape": box_shape, "fill": box_fill });
    if let (Some(mut o), Value::Object(k)) = (outline(look, scx.palette), &mut kind) {
        // A radio's ring left at `lineStyle w="0"` (or unset) is the player's
        // default ring, 3 px on a 1280-wide slide.
        let set_width = look
            .and_then(|b| b.child("lineStyle"))
            .and_then(|l| l.attr("w"))
            .and_then(|w| w.parse::<f64>().ok())
            .is_some_and(|w| w.is_finite() && w > 0.0);
        if radio && !set_width {
            o["width"] = json!(round(RADIO_RING * scale));
        }
        k.insert("outline".into(), o);
    }
    let inset = round(side * (1.0 - mark_share) / 2.0);
    let check = json!({
        "id": "check",
        "kind": { "type": "shape", "shape": mark_shape, "fill": to_hex(mark) },
        "frame": {
            "x": inset,
            "y": inset,
            "w": round(side * mark_share),
            "h": round(side * mark_share),
        },
    });
    let id = scx.new_id("obj", None);
    let name = obj.get("name").and_then(Value::as_str).map_or_else(
        || if radio { "Radio button" } else { "Check box" }.to_string(),
        |n| format!("{n} box"),
    );
    let mut part = json!({
        "id": id,
        "name": name,
        "kind": kind,
        "frame": {
            "x": round(x + BOX_GAP * scale),
            "y": round(y + (h - side) / 2.0),
            "w": round(side),
            "h": round(side),
        },
        "states": [{ "name": "selected", "extras": [check] }],
    });
    follow(obj, &mut part);
    scx.states.insert(id, vec!["selected".to_string()]);
    let mut parts = [part];
    join_group(scx, obj, &mut parts);
    let [part] = parts;
    Some(part)
}
