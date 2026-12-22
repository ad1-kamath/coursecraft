//! Object states (catalog page `states.md`): the states an object can change to, what
//! each one changes, and the Normal state's copy that replaces the base look.

use serde_json::{Map, Value, json};

use super::colors::to_hex;
use super::objects::{
    SlideCx, clip, fill, frame, gradient, ltrb, outline, placeholder, resized_size, rich,
    shape_text, styled, text_insets, vector_kind,
};
use super::values::first_child;
use crate::model::Item;

/// Hidden with the timeline's eye toggle: bit `0x20` of the object's `state` flags.
/// The published player leaves such an object out until a trigger shows it.
pub(crate) fn hidden_on_timeline(el: &Item) -> bool {
    el.attr("state")
        .and_then(|s| s.parse::<u64>().ok())
        .is_some_and(|f| f & 0x20 != 0)
}

/// A `Normal` state that carries its own copy of the object replaces the base
/// look: the published player draws the copy's fill and text, not the base's.
pub(crate) fn apply_normal_state(scx: &SlideCx<'_>, el: &Item, kind: &mut Value) {
    let Some(copy) = el.child("stateLst").and_then(|list| {
        list.elements()
            .take(32)
            .find(|s| state_name(s.attr("name").unwrap_or_default()) == "normal")
            .and_then(|s| s.child("shapeLst"))
            .and_then(first_child)
    }) else {
        return;
    };
    let Value::Object(k) = kind else { return };
    match k.get("type").and_then(Value::as_str) {
        Some("shape") => {
            // A picture fill stays; a gradient gives way to the copy's own fill.
            let picture = k
                .get("fill_style")
                .and_then(|f| f.get("type"))
                .and_then(Value::as_str)
                == Some("picture");
            if !picture {
                let copy_fill = fill(copy.child("bG"), scx.palette);
                if copy_fill.is_some() {
                    k.remove("fill_style");
                }
                match copy_fill {
                    Some(Some(c)) => {
                        k.insert("fill".into(), json!(to_hex(c)));
                    }
                    Some(None) => {
                        k.insert("fill".into(), json!("#00000000"));
                    }
                    None => {}
                }
                if let Some((style, _)) = gradient(copy.child("bG"), scx.palette) {
                    k.insert("fill_style".into(), style);
                }
            }
            if let Some(o) = outline(copy.child("bG"), scx.palette) {
                k.insert("outline".into(), o);
            } else if copy
                .child("bG")
                .is_some_and(|bg| bg.child("noLine").is_some())
            {
                k.remove("outline");
            }
            if let Some(t) = rich(scx, copy) {
                let mut text = shape_text(t, el, placeholder(scx, el));
                copy_insets(scx, el, copy, &mut text);
                k.insert("text".into(), text);
            }
        }
        Some("text") => {
            if let Some(t) = rich(scx, copy) {
                for key in ["text", "style", "runs", "paragraphs"] {
                    k.remove(key);
                }
                let mut text = Value::Object(styled(t, el, placeholder(scx, el)));
                copy_insets(scx, el, copy, &mut text);
                if let Value::Object(m) = text {
                    k.extend(m);
                }
            }
        }
        _ => {}
    }
}

/// Built-in state names as CourseCraft spells them; custom names kept as written.
pub(crate) fn state_name(name: &str) -> String {
    match name {
        "Normal" => "normal".into(),
        "Hover" => "hover".into(),
        "Down" => "down".into(),
        "Visited" => "visited".into(),
        "Selected" => "selected".into(),
        "Disabled" => "disabled".into(),
        "Hidden" => "hidden".into(),
        "Drop Correct" => "drop_correct".into(),
        "Drop Incorrect" => "drop_incorrect".into(),
        other => clip(other.trim(), 64),
    }
}

/// States other than Normal, each as a `StateDef` carrying what differs from the
/// base object: text, fill or picture.
pub(crate) fn states(scx: &SlideCx<'_>, el: &Item, base: &Map<String, Value>) -> Vec<Value> {
    let Some(list) = el.child("stateLst") else {
        return Vec::new();
    };
    let base_kind = base.get("kind");
    // A Normal copy with shapes of its own beside the object's: those are slide
    // objects too, so other states' extra shapes would draw them twice.
    let normal_extras = list.elements().take(32).any(|s| {
        state_name(s.attr("name").unwrap_or_default()) == "normal"
            && s.child("shapeLst")
                .is_some_and(|l| l.elements().nth(1).is_some())
    });
    let mut out: Vec<Value> = Vec::new();
    for state in list.elements().take(32) {
        let name = state_name(state.attr("name").unwrap_or_default());
        if name.is_empty() || name == "normal" || name == "hidden" {
            continue;
        }
        if out
            .iter()
            .any(|s| s.get("name").and_then(Value::as_str) == Some(name.as_str()))
        {
            continue;
        }
        let mut def = Map::new();
        def.insert("name".into(), json!(name));
        if let Some(copy) = state.child("shapeLst").and_then(first_child) {
            state_overrides(scx, el, copy, base_kind, &mut def);
            if !normal_extras {
                let extras = extras(scx, state, copy, &name);
                if !extras.is_empty() {
                    def.insert("extras".into(), Value::Array(extras));
                }
            }
        }
        out.push(Value::Object(def));
    }
    out
}

fn state_overrides(
    scx: &SlideCx<'_>,
    el: &Item,
    copy: &Item,
    base_kind: Option<&Value>,
    def: &mut Map<String, Value>,
) {
    let base_type = base_kind
        .and_then(|k| k.get("type"))
        .and_then(Value::as_str);
    // A state's `noFill` is a fill of its own: transparent, clearing any picture
    // or gradient style the base shape carries.
    if base_type == Some("shape") && matches!(fill(copy.child("bG"), scx.palette), Some(None)) {
        let has_style = base_kind.and_then(|k| k.get("fill_style")).is_some();
        if has_style
            || base_kind
                .and_then(|k| k.get("fill"))
                .and_then(Value::as_str)
                != Some("#00000000")
        {
            def.insert("fill".into(), json!("#00000000"));
        }
        if has_style {
            def.insert("clear_fill_style".into(), json!(true));
        }
    }
    if base_type == Some("shape")
        && let Some(Some(c)) = fill(copy.child("bG"), scx.palette)
    {
        let hex = to_hex(c);
        let base_style = base_kind.and_then(|k| k.get("fill_style"));
        let base_gradient = base_style
            .and_then(|f| f.get("type"))
            .and_then(Value::as_str)
            == Some("linear");
        match gradient(copy.child("bG"), scx.palette) {
            Some((style, _)) => {
                if base_style != Some(&style) {
                    def.insert("fill".into(), json!(hex));
                    def.insert("fill_style".into(), style);
                }
            }
            None => {
                if base_kind
                    .and_then(|k| k.get("fill"))
                    .and_then(Value::as_str)
                    != Some(hex.as_str())
                    || base_gradient
                {
                    def.insert("fill".into(), json!(hex));
                }
                // A solid state over a gradient base shows its own colour only.
                if base_gradient {
                    def.insert("clear_fill_style".into(), json!(true));
                }
            }
        }
    }
    if base_type == Some("shape")
        && let Some(o) = outline(copy.child("bG"), scx.palette)
        && base_kind.and_then(|k| k.get("outline")) != Some(&o)
    {
        def.insert("outline".into(), o);
    }
    // A state's `noLine` removes the base outline rather than inheriting it.
    if base_type == Some("shape")
        && copy
            .child("bG")
            .is_some_and(|bg| bg.child("noLine").is_some())
        && base_kind.and_then(|k| k.get("outline")).is_some()
    {
        def.insert("clear_outline".into(), json!(true));
    }
    let base_text = match base_type {
        Some("shape") => base_kind
            .and_then(|k| k.get("text"))
            .and_then(|t| t.get("text")),
        _ => base_kind.and_then(|k| k.get("text")),
    };
    // A copy whose formatted text is empty shows no text (a visited button that
    // swaps its number for a tick, say). A blank `text` element is that empty
    // formatted text even beside a stale `fmtText` (which counts only where
    // there is no `text`), so its presence clears the text too.
    if matches!(base_type, Some("shape" | "text"))
        && rich(scx, copy).is_none()
        && (formatted_text(copy) || copy.child("text").is_some())
        && copy
            .child("plain")
            .is_some_and(|p| p.text().trim().is_empty())
        && base_text
            .and_then(Value::as_str)
            .is_some_and(|t| !t.trim().is_empty())
    {
        def.insert("text".into(), json!(""));
    }
    if matches!(base_type, Some("shape" | "text"))
        && let Some(t) = rich(scx, copy)
    {
        if base_text.and_then(Value::as_str) != Some(t.text.as_str()) {
            def.insert("text".into(), json!(t.text));
        }
        // A copy that stores its text as plain text only keeps the base's look:
        // the published player draws it with the Normal formatting.
        if !formatted_text(copy) {
            return;
        }
        // The look of the text changes too (a hover turning the label white, say):
        // carry the state's own style and runs when they differ from the base's.
        let base_text_obj = match base_type {
            Some("shape") => base_kind.and_then(|k| k.get("text")),
            _ => base_kind,
        };
        let ph = placeholder(scx, el);
        let mut state_text = if base_type == Some("shape") {
            shape_text(t, el, ph)
        } else {
            Value::Object(styled(t, el, ph))
        };
        let own_area = copy_insets(scx, el, copy, &mut state_text);
        // A copy of another size (stale) gives no text area: the object's, as the
        // base text has it, holds. The element's own `bounds` can be stale too (left
        // from an earlier size), so they never win over the base's.
        if let (Some(Value::Object(style)), Some(insets)) = (
            state_text.get_mut("style"),
            base_text_obj
                .and_then(|b| b.get("style"))
                .and_then(|st| st.get("insets")),
        ) && (!own_area || !style.contains_key("insets"))
        {
            style.insert("insets".into(), insets.clone());
        }
        for (from, to) in [("style", "text_style"), ("runs", "runs")] {
            let theirs = state_text.get(from);
            let ours = base_text_obj.and_then(|b| b.get(from));
            if let Some(v) = theirs
                && Some(v) != ours
            {
                def.insert(to.into(), v.clone());
            }
        }
    }
}

/// Whether `copy` stores formatted text (paragraphs or a text document), not
/// only the plain text a state copy keeps when its look follows Normal.
/// `fmtText` counts only where there is no `text` (see [`rich`]).
fn formatted_text(copy: &Item) -> bool {
    copy.child("parLst")
        .is_some_and(|pl| pl.elements().next().is_some())
        || copy
            .child("text")
            .or_else(|| copy.child("fmtText"))
            .is_some_and(|t| !t.text().trim().is_empty())
}

/// A state copy the object's size takes its text area from its own `bounds`: the
/// object's can be stale (left from an earlier size) where the copy's fit.
/// Returns whether the copy gave the text area.
fn copy_insets(scx: &SlideCx<'_>, el: &Item, copy: &Item, text: &mut Value) -> bool {
    let size = |e: &Item| {
        let (l, t, r, b) = ltrb(e);
        ((r - l).abs(), (b - t).abs())
    };
    // A member resized with its group is drawn at its copy's size (see
    // `resized_size`), so the copy's margins are the ones that fit.
    let ((w, h), (cw, ch)) = (resized_size(scx, el).unwrap_or(size(el)), size(copy));
    if (w - cw).abs() >= 1.0 || (h - ch).abs() >= 1.0 {
        return false;
    }
    if let (Some(insets), Some(Value::Object(style))) = (text_insets(copy), text.get_mut("style")) {
        style.insert("insets".into(), insets);
        return true;
    }
    false
}

/// The vector shapes a state copy draws beside the object (a tick on a visited
/// button), as the state's extras: frames relative to the copy's corner. They
/// are placed for the object's size even where the copy's own size is stale, so
/// they are not scaled.
fn extras(scx: &SlideCx<'_>, state: &Item, copy: &Item, name: &str) -> Vec<Value> {
    let Some(list) = state.child("shapeLst") else {
        return Vec::new();
    };
    let (l, t, r, b) = ltrb(copy);
    let (ox, oy) = (f64::from(l.min(r)), f64::from(t.min(b)));
    let round = |v: f64| (v * 100.0).round() / 100.0;
    // Extra ids allow only `[A-Za-z0-9_-]`; a state name may hold spaces.
    let stem: String = name
        .chars()
        .take(100)
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    list.elements()
        .skip(1)
        .take(16)
        .filter(|e| matches!(e.local(), "importedVector" | "freeForm"))
        .filter_map(|e| Some((e, vector_kind(scx, e)?)))
        .enumerate()
        .map(|(i, (e, kind))| {
            let f = frame(e);
            let at = |key: &str| f.get(key).and_then(Value::as_f64).unwrap_or(0.0);
            json!({
                "id": format!("{stem}-{}", i + 1),
                "kind": kind,
                "frame": {
                    "x": round(at("x") - ox),
                    "y": round(at("y") - oy),
                    "w": round(at("w")),
                    "h": round(at("h")),
                },
            })
        })
        .collect()
}
