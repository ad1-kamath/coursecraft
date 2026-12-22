//! Slides and layers (catalog page `slides.md`): a slide's objects, layers, triggers,
//! question, transition and notes, as one CourseCraft slide.
//!
//! A slide root is a `sld` or a `bankSld` and a layer a `sldLayer` or a
//! `feedBackLayer`, so both are read by name; their parts are typed.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

use super::colors::Palette;
use super::context::Ctx;
use super::forms;
use super::objects::{self, PendingTrigger, SlideCx, TrigEl};
use super::questions;
use super::text::{self, Fonts};
use super::timeline;
use super::triggers::{self, SlideInfo};
use super::values::{elements, guid};
use crate::model::{Element, Item, Note, Ph, ShapeLst, TmProps, Trans};

/// `trans`: the transition into the slide.
fn transition(root: &Item) -> Option<Value> {
    let t = root.first::<Trans>()?;
    let kind = elements(&t.children).next()?;
    let dur = t
        .dur
        .as_ref()
        .map(|d| d.0.as_str())
        .or(kind.attr("dur"))
        .and_then(crate::xml::iso_duration_ms)
        .unwrap_or(500)
        .clamp(100, 10_000);
    let from = match kind.attr("dir") {
        Some("l") => "left",
        Some("r") => "right",
        Some("t" | "up") => "top",
        Some("d" | "down" | "b") => "bottom",
        _ => "right",
    };
    let mut v = match kind.local() {
        "none" => return None,
        "fade" if kind.attr("type") == Some("thruBlack") => json!({ "type": "fade_black" }),
        "push" => json!({ "type": "push", "from": from }),
        "cover" => json!({ "type": "cover", "from": from }),
        "uncover" => json!({ "type": "uncover", "from": from }),
        "wipe" => json!({ "type": "wipe", "from": from }),
        "zoom" => json!({ "type": "zoom" }),
        "dissolve" => json!({ "type": "dissolve" }),
        _ => json!({ "type": "fade" }),
    };
    if let Value::Object(m) = &mut v {
        m.insert("duration_ms".into(), json!(dur));
    }
    Some(v)
}

/// `tmProps@min`: the timeline's length.
fn duration(el: &Item) -> u32 {
    el.first::<TmProps>()
        .and_then(|t| t.min.as_ref()?.ms())
        .unwrap_or(5_000)
        .clamp(100, 3_600_000)
}

/// A slide's or layer's own triggers (`trigLst › trig`).
fn own_triggers(el: &Item) -> impl Iterator<Item = TrigEl<'_>> {
    objects::trigger_list(el)
}

/// A slide's own picture background (`bg › picFill`) as a slide-sized rectangle
/// under every object, since the model's slide background is a colour only.
/// `@trans` is the picture's transparency in percent; `@tile` repeats it.
fn background_picture(cx: &mut Ctx<'_>, scx: &mut SlideCx<'_>, root: &Item) -> Option<Value> {
    let fill = root.child("bg")?.child("picFill")?;
    let src = cx.media_for(guid(fill, "assetG"), scx.slide_no, "slide background")?;
    let opacity = 1.0
        - super::values::num_f32(fill, "trans")
            .filter(|t| t.is_finite())
            .unwrap_or(0.0)
            .clamp(0.0, 100.0)
            / 100.0;
    let mode = if fill.attr("tile") == Some("true") {
        "tile"
    } else {
        "stretch"
    };
    let (w, h) = cx.slide_size;
    let mut obj = json!({
        "id": scx.new_id("background", None),
        "name": "Slide background",
        "kind": {
            "type": "shape",
            "shape": "rectangle",
            "fill": "#00000000",
            "fill_style": { "type": "picture", "src": src, "mode": mode },
        },
        "frame": { "x": 0, "y": 0, "w": w, "h": h },
        "timing": { "start_ms": 0 },
        "locked": true,
    });
    if opacity < 1.0
        && let Some(m) = obj.as_object_mut()
    {
        m.insert("opacity".into(), json!((opacity * 1000.0).round() / 1000.0));
    }
    Some(obj)
}

/// The see-through colour a layer's own layout master lays over the slide (a
/// feedback master's white wash, `bg › solidFill` with an alpha), as a locked
/// full-slide rectangle under the layer's objects. `None` when the layer or its
/// layout sets a background of its own (`noFill` included), or the master's is
/// opaque, missing or clear.
fn layer_wash(
    cx: &Ctx<'_>,
    scx: &mut SlideCx<'_>,
    layer: &Item,
    layout: &Item,
    master: &Item,
) -> Option<Value> {
    if [layer, layout]
        .into_iter()
        .any(|e| objects::fill(e.child("bg"), scx.palette).is_some())
    {
        return None;
    }
    let color = objects::fill(master.child("bg"), scx.palette)??;
    if color.a == 0 || color.a == 255 {
        return None;
    }
    let (w, h) = cx.slide_size;
    Some(json!({
        "id": scx.new_id("obj", None),
        "name": "Layer background",
        "kind": {
            "type": "shape",
            "shape": "rectangle",
            "fill": super::colors::to_hex(color),
        },
        "frame": { "x": 0, "y": 0, "w": w, "h": h },
        "timing": { "start_ms": 0 },
        "locked": true,
    }))
}

/// Whether an object is the slide's picture background from [`background_picture`].
pub(crate) fn is_background(o: &Value) -> bool {
    o.get("id")
        .and_then(Value::as_str)
        .is_some_and(|id| id.starts_with("background"))
}

/// A layout's placeholders by GUID, and by kind (`ph@type`, keyed `type:<kind>`)
/// where the layout holds only one of that kind: a slide object whose `ph@g`
/// names no placeholder still finds its layout's title by kind.
fn placeholders_of(layout: &Item) -> HashMap<String, &Item> {
    let phs: Vec<&Item> = layout
        .first::<ShapeLst>()
        .into_iter()
        .flat_map(|l| l.children.iter())
        .filter(|i| i.get::<Ph>().is_some())
        .collect();
    let mut out: HashMap<String, &Item> = phs
        .iter()
        .filter_map(|ph| guid(ph, "g").map(|g| (g.to_string(), *ph)))
        .collect();
    let mut kinds: HashMap<&str, Option<&Item>> = HashMap::new();
    for ph in &phs {
        if let Some(kind) = ph.child("ph").and_then(|p| p.attr("type")) {
            kinds
                .entry(kind)
                .and_modify(|v| *v = None)
                .or_insert(Some(*ph));
        }
    }
    for (kind, ph) in kinds {
        if let Some(ph) = ph {
            out.insert(format!("type:{kind}"), ph);
        }
    }
    out
}

/// A master's placeholders by kind (`ph@type`); the first of each kind wins.
fn placeholders_by_kind(master: &Item) -> HashMap<&str, &Item> {
    let mut out = HashMap::new();
    for ph in master
        .first::<ShapeLst>()
        .into_iter()
        .flat_map(|l| l.children.iter())
    {
        if let Some(kind) = ph.child("ph").and_then(|p| p.attr("type")) {
            out.entry(kind).or_insert(ph);
        }
    }
    out
}

/// `layout_of` finds a master and layout part by the GUID a slide or layer names
/// the layout by.
#[allow(clippy::too_many_arguments)]
pub(crate) fn convert<'a>(
    cx: &mut Ctx<'_>,
    root: &'a Item,
    parts: Option<(&'a Item, &'a Item)>,
    layout_of: &dyn Fn(&str) -> Option<(&'a Item, &'a Item)>,
    slide_no: usize,
    id: &str,
    palette: &'a Palette,
    fonts: &'a Fonts,
) -> Value {
    let mut scx = SlideCx::new(slide_no, palette, fonts);
    scx.present = guids_in(root);
    if let Some((_, layout)) = parts {
        scx.placeholders = placeholders_of(layout);
    }
    scx.question_parts = forms::parts(root.child("shapeLst"));
    let mut base = objects::surface(cx, &mut scx, root.child("shapeLst"), None);
    scx.question_parts.clear();
    scx.snapshot_scope(None);
    if let Some(bg) = background_picture(cx, &mut scx, root) {
        base.insert(0, bg);
    }
    let layer_els: Vec<&Item> = root
        .child("sldLayerLst")
        .map(|l| l.elements().take(200).collect())
        .unwrap_or_default();
    let mut layer_ids = Vec::new();
    for l in &layer_els {
        layer_ids.push(scx.new_id("layer", guid(l, "g")));
    }
    alias_feedback_layers(&mut scx, root, &layer_els, &layer_ids);
    let mut layer_objects: Vec<Vec<Value>> = Vec::new();
    let slide_layout = guid(root, "layoutG");
    for (i, l) in layer_els.iter().enumerate() {
        // A layer on a layout of its own (a feedback layer, say) draws that layout's
        // master's objects (a feedback master's box and badge), then the layout's,
        // under its own, and its placeholders shape the layer's text.
        let own_layout = guid(l, "layoutG")
            .filter(|g| Some(*g) != slide_layout)
            .and_then(layout_of);
        let mut objs = Vec::new();
        let saved = own_layout.map(|(master, lay)| {
            scx.skip_placeholders = true;
            objs.extend(layer_wash(cx, &mut scx, l, lay, master));
            // A layout that sets `showMasterSp="true"` (a feedback master's Blank
            // layout) publishes none of the master's objects on its layers; the
            // feedback layouts, all `false`, publish them.
            if lay.attr("showMasterSp") != Some("true") {
                objs.extend(objects::surface(
                    cx,
                    &mut scx,
                    master.child("shapeLst"),
                    Some(i),
                ));
            }
            objs.extend(objects::surface(
                cx,
                &mut scx,
                lay.child("shapeLst"),
                Some(i),
            ));
            scx.skip_placeholders = false;
            scx.master_placeholders = placeholders_by_kind(master);
            std::mem::replace(&mut scx.placeholders, placeholders_of(lay))
        });
        objs.extend(objects::surface(cx, &mut scx, l.child("shapeLst"), Some(i)));
        if let Some(p) = saved {
            scx.placeholders = p;
            scx.master_placeholders.clear();
        }
        // This layer's copies of its layout's and master's objects are its own:
        // references from its triggers resolve to them, not to a later layer's.
        scx.snapshot_scope(Some(i));
        layer_objects.push(objs);
        for trig in own_triggers(l) {
            scx.triggers.push(PendingTrigger {
                layer: Some(i),
                owner: None,
                choice: None,
                trig,
            });
        }
    }
    // The master's and the layout's own triggers stay on the CourseCraft master
    // (`masters::convert`), which runs them on every slide before the slide's own; the
    // scene-relative ones are converted for each slide there and added by
    // `masters::place_on_slide`.
    for trig in own_triggers(root) {
        scx.triggers.push(PendingTrigger {
            layer: None,
            owner: None,
            choice: None,
            trig,
        });
    }
    {
        let mut surfaces: Vec<&mut Vec<Value>> = vec![&mut base];
        surfaces.extend(layer_objects.iter_mut());
        timeline::attach_paths(cx, &mut scx, &mut surfaces);
    }

    let mut choices = HashMap::new();
    let question = questions::convert(cx, &scx, root, &base, &mut choices);
    if question.is_none() {
        choices.clear();
    }
    // The published player wraps a question's title box whatever its `wrap`
    // says; a long prompt kept on one line would run off the slide.
    if let Some(prompt_id) = question
        .as_ref()
        .and_then(|q| q.get("prompt_object"))
        .and_then(Value::as_str)
        && let Some(kind) = base
            .iter_mut()
            .find(|o| o.get("id").and_then(Value::as_str) == Some(prompt_id))
            .and_then(|o| o.get_mut("kind"))
    {
        // A text box, or a filled one imported as a shape carrying the text.
        for path in ["/style", "/text/style"] {
            if let Some(style) = kind.pointer_mut(path).and_then(Value::as_object_mut) {
                style.remove("wrap");
            }
        }
    }
    let info = SlideInfo {
        layer_ids: &layer_ids,
        slide_g: guid(root, "g"),
        has_question: question.is_some(),
        choices: &choices,
    };
    let pending = std::mem::take(&mut scx.triggers);
    let mut base_triggers = Vec::new();
    let mut layer_triggers: Vec<Vec<Value>> = vec![Vec::new(); layer_els.len()];
    for (layer, t) in radio_set_triggers(&scx.radio_sets) {
        match layer.and_then(|i| layer_triggers.get_mut(i)) {
            Some(list) => list.push(t),
            None => base_triggers.push(t),
        }
    }
    for p in &pending {
        let made = triggers::convert(cx, &scx, &info, p);
        match p.layer.and_then(|i| layer_triggers.get_mut(i)) {
            Some(list) => list.extend(made),
            None => base_triggers.extend(made),
        }
    }

    let mut s = Map::new();
    s.insert("id".into(), json!(id));
    s.extend(story_slide_uid(info.slide_g).map(|uid| ("uid".into(), json!(uid))));
    let name = root.attr("name").unwrap_or_default().trim();
    let title = if name.is_empty() {
        format!("Slide {slide_no}")
    } else {
        name.chars().take(200).collect()
    };
    s.insert("title".into(), json!(title));
    s.insert("duration_ms".into(), json!(duration(root)));
    let (background, note) = super::masters::Background::of(root, palette);
    background.apply(&mut s);
    if let Some(note) = note {
        cx.report
            .note(Some(slide_no), crate::NoteKind::Object, note);
    }
    // Each group record goes with the surface whose objects use it.
    let mut records = std::mem::take(&mut scx.groups);
    let groups = take_used_groups(&mut records, &base);
    s.insert("objects".into(), Value::Array(base));
    let layers: Vec<Value> = layer_els
        .iter()
        .zip(layer_ids.iter())
        .zip(layer_objects.into_iter().zip(layer_triggers))
        .map(|((l, lid), (objs, trigs))| {
            let groups = take_used_groups(&mut records, &objs);
            layer_json(l, lid, objs, trigs, groups)
        })
        .collect();
    if !layers.is_empty() {
        s.insert("layers".into(), Value::Array(layers));
    }
    if !groups.is_empty() {
        s.insert("groups".into(), Value::Array(groups));
    }
    if !base_triggers.is_empty() {
        s.insert("triggers".into(), Value::Array(base_triggers));
    }
    if let Some(q) = question {
        s.insert("question".into(), q);
    }
    if let Some(t) = transition(root) {
        s.insert("transition".into(), t);
    }
    if let Some(note) = root.first::<Note>() {
        let notes = text::plain_notes(&note.text());
        if !notes.is_empty() {
            s.insert("notes".into(), json!(notes));
        }
    }
    Value::Object(s)
}

/// One layer: `sldLayer` or `feedBackLayer`, read by name.
/// The group records `objects` name, taken out of `records`.
fn take_used_groups(records: &mut Vec<Value>, objects: &[Value]) -> Vec<Value> {
    let used: HashSet<&str> = objects
        .iter()
        .filter_map(|o| o.get("group").and_then(Value::as_str))
        .collect();
    let (mine, rest): (Vec<Value>, Vec<Value>) =
        std::mem::take(records).into_iter().partition(|g| {
            g.get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| used.contains(id))
        });
    *records = rest;
    mine
}

fn layer_json(
    l: &Item,
    id: &str,
    objects: Vec<Value>,
    triggers: Vec<Value>,
    groups: Vec<Value>,
) -> Value {
    let name = l.attr("name").unwrap_or_default().trim();
    let name = if name.is_empty() {
        if l.local() == "feedBackLayer" {
            // The kind of feedback (`Correct`, `Incorrect`, …) the layer was made as.
            l.attr("defaultName")
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .unwrap_or("Feedback")
                .chars()
                .take(200)
                .collect()
        } else {
            format!(
                "Layer {}",
                id.trim_start_matches(|c: char| !c.is_ascii_digit())
            )
        }
    } else {
        name.chars().take(200).collect()
    };
    let mut m = Map::new();
    m.insert("id".into(), json!(id));
    m.insert("name".into(), json!(name));
    m.insert("duration_ms".into(), json!(duration(l)));
    if !objects.is_empty() {
        m.insert("objects".into(), Value::Array(objects));
    }
    if !triggers.is_empty() {
        m.insert("triggers".into(), Value::Array(triggers));
    }
    if !groups.is_empty() {
        m.insert("groups".into(), Value::Array(groups));
    }
    let on = |k: &str| matches!(l.attr(k), Some("true" | "True"));
    m.insert("pause_base_timeline".into(), json!(on("pause")));
    m.insert("prevent_base_clicks".into(), json!(on("modal")));
    // `stop` is the "hide other slide layers" option; layers hide the others unless told not to.
    if matches!(l.attr("stop"), Some("false" | "False")) {
        m.insert("hide_other_layers".into(), json!(false));
    }
    if on("hideEnd") {
        m.insert("hide_when_timeline_ends".into(), json!(true));
    }
    Value::Object(m)
}

/// The most radio buttons of one set that are kept mutually exclusive.
const MAX_RADIOS_PER_SET: usize = 64;
/// The most exclusivity triggers one slide gets from its button sets.
const MAX_RADIO_TRIGGERS: usize = 4_096;

/// A button set's behaviour as triggers: clicking a radio button returns every
/// other button of its set (same layer, same `grpId`) to Normal. The click then
/// selects the clicked one by the built-in Selected toggle.
fn radio_set_triggers(sets: &[(Option<usize>, String, String)]) -> Vec<(Option<usize>, Value)> {
    // Exclusivity costs one trigger per ordered pair, so each set keeps only its
    // first `MAX_RADIOS_PER_SET` buttons and the slide stops at
    // `MAX_RADIO_TRIGGERS`: a hostile file cannot grow a quadratic pile.
    let mut order: Vec<(Option<usize>, &str)> = Vec::new();
    let mut groups: HashMap<(Option<usize>, &str), Vec<&str>> = HashMap::new();
    for (layer, set, radio) in sets {
        let key = (*layer, set.as_str());
        let members = groups.entry(key).or_insert_with(|| {
            order.push(key);
            Vec::new()
        });
        if members.len() < MAX_RADIOS_PER_SET {
            members.push(radio.as_str());
        }
    }
    let mut out = Vec::new();
    for key in &order {
        let Some(members) = groups.get(key) else {
            continue;
        };
        for clicked in members {
            for other in members {
                if other == clicked {
                    continue;
                }
                if out.len() >= MAX_RADIO_TRIGGERS {
                    return out;
                }
                out.push((
                    key.0,
                    json!({
                        "action": { "action": "change_state", "object": other, "state": "normal" },
                        "when": { "event": "click", "object": clicked },
                    }),
                ));
            }
        }
    }
    out
}

/// A question names its Correct, Incorrect and Try Again layers in `intrProps`
/// (`corFbG`, `incFbG`, `tryFbG`), but those GUIDs can outlive the layers they named
/// (a slide copied or rebuilt keeps the old ones). A GUID that names no layer then
/// stands for the one layer made as that kind of feedback (`feedBackLayer@defaultName`)
/// or named after it, so the question and triggers that show or hide it still work.
fn alias_feedback_layers(scx: &mut SlideCx<'_>, root: &Item, layers: &[&Item], ids: &[String]) {
    let Some(props) = root
        .child("shapeLst")
        .and_then(|l| l.elements().find(|e| e.local().ends_with("Intr")))
        .and_then(|i| i.child("intrProps"))
    else {
        return;
    };
    for (attr, kind) in [
        ("corFbG", "correct"),
        ("incFbG", "incorrect"),
        ("tryFbG", "try again"),
    ] {
        let Some(g) = guid(props, attr) else { continue };
        if scx.ids.contains_key(g) {
            continue;
        }
        let is_kind = |l: &&Item| {
            [l.attr("defaultName"), l.attr("name")]
                .into_iter()
                .flatten()
                .any(|n| n.trim().eq_ignore_ascii_case(kind))
        };
        let mut found = layers.iter().zip(ids).filter(|(l, _)| is_kind(l));
        if let (Some((_, id)), None) = (found.next(), found.next()) {
            scx.ids.insert(g.to_string(), id.clone());
        }
    }
}

/// Every `@g` in `root`'s tree (at most 100 000 elements visited).
/// A slide uid from Storyline's slide GUID. The GUID survives re-imports while slide
/// ids are renumbered, so a learner's saved progress follows the slide to a
/// re-imported, republished course.
fn story_slide_uid(guid: Option<&str>) -> Option<String> {
    let guid = guid.map(str::trim).filter(|g| !g.is_empty())?;
    Some(coursecraft_course::stable_uid(&[
        b"story-slide",
        guid.as_bytes(),
    ]))
}

fn guids_in(root: &Item) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut stack = vec![root];
    let mut visited = 0usize;
    while let Some(el) = stack.pop() {
        visited += 1;
        if visited > 100_000 {
            break;
        }
        if let Some(g) = guid(el, "g") {
            out.insert(g.to_string());
        }
        stack.extend(el.elements());
    }
    out
}
