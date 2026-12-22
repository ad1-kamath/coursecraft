//! Slide objects: each element of a `shapeLst` becomes a CourseCraft object
//! (JSON in the course model's own shape), or a report note when it has no
//! equivalent yet (catalog page `objects.md`). Every kind of object is its own element, so
//! objects are read by name; their parts (`loc`, `bounds`, `rndC`, `trigLst`) are typed.

use std::collections::{HashMap, HashSet};

use coursecraft_course::{MAX_OBJECT_FRAME_SIZE, shape_kind_for_ooxml};
use craft_drawingml::color::Rgba;
use serde_json::{Map, Value, json};

use super::colors::{Palette, resolve, to_hex};
use super::context::Ctx;
use super::states::{apply_normal_state, hidden_on_timeline, state_name, states};
use super::text::{self, Fonts, RichText};
use super::timeline::{
    PendingPath, animation, inherit_group_animation, is_motion_path, motion_path, paragraph_start,
    timing,
};
use super::values::{first_child, flag, guid, n_f32, num, num_f32};
use crate::NoteKind;
use crate::model::{Bounds, Element, Item, Loc, RndC, TrigLst};

/// One trigger waiting for every object id on its slide to be known.
pub(crate) struct PendingTrigger<'a> {
    /// `None` for the base layer, `Some(i)` for layer `i`.
    pub(crate) layer: Option<usize>,
    /// The CourseCraft id of the object that owns the trigger, if an object does.
    pub(crate) owner: Option<String>,
    /// The source GUID of the question choice (a choice list's radio button) that
    /// owns the trigger: a click on it is the learner selecting that choice.
    pub(crate) choice: Option<&'a str>,
    pub(crate) trig: TrigEl<'a>,
}

/// A trigger element's children: a `trig`, or one of the quiz triggers a results slide
/// carries (`submitQuizTrig`, `reviewQuizTrig`, `resetQuizTrig`,
/// `gotoFirstInQuizTrig`), which hold the same `data` and `condLst`.
#[derive(Clone, Copy)]
pub(crate) struct TrigEl<'a>(&'a [Item]);

impl<'a> TrigEl<'a> {
    pub(crate) fn first<T: Element>(self) -> Option<&'a T> {
        self.0.iter().find_map(T::from_item)
    }
}

/// The triggers in an element's `trigLst`, in order.
pub(crate) fn trigger_list(el: &Item) -> impl Iterator<Item = TrigEl<'_>> {
    el.first::<TrigLst>()
        .into_iter()
        .flat_map(|l| l.children.iter())
        // `type="internal"` triggers are the editor's own (`fakeTrigger`, a jump
        // to the next slide on start on every quiz slide): the published player
        // never runs them.
        .filter(|i| !(i.name() == Some("trig") && i.attr("type") == Some("internal")))
        .filter(|i| {
            matches!(
                i.name(),
                Some(
                    "trig"
                        | "submitQuizTrig"
                        | "reviewQuizTrig"
                        | "resetQuizTrig"
                        | "gotoFirstInQuizTrig"
                )
            )
        })
        .map(|i| TrigEl(i.items()))
}

/// Per-slide conversion state.
pub(crate) struct SlideCx<'a> {
    pub(crate) slide_no: usize,
    pub(crate) palette: &'a Palette,
    pub(crate) fonts: &'a Fonts,
    /// Source GUID → CourseCraft id, for objects, layers and groups on this slide.
    pub(crate) ids: HashMap<String, String>,
    /// A snapshot of `ids` per surface (`None` for the base layer), taken when
    /// that surface finishes converting. Two layers sharing a layout each get
    /// their own copy of the layout's and master's objects under the same
    /// source GUIDs, so a deferred reference (a trigger naming a master
    /// object) resolves in the scope of the surface that holds it: the layer
    /// that owns the trigger, not whichever copy converted last.
    pub(crate) scopes: HashMap<Option<usize>, HashMap<String, String>>,
    /// Every `@g` in the slide's document, imported or not. Empty when unknown (a master):
    /// a trigger reference outside it names something deleted from the slide.
    pub(crate) present: HashSet<String>,
    /// (surface, source motion-path GUID) → (object id, path id). A path's GUID
    /// repeats when its master's objects are copied onto several layers.
    pub(crate) paths: HashMap<(Option<usize>, String), (String, String)>,
    /// (object GUID, emphasis GUID) → the emphasis an Emphasize action plays, or the
    /// name of an emphasis kind that has no equivalent. An emphasis GUID is unique
    /// only inside its object: copies of an object keep it.
    pub(crate) emphasis: HashMap<(String, String), Result<Value, String>>,
    /// Object id → its state names as CourseCraft stores them.
    pub(crate) states: HashMap<String, Vec<String>>,
    /// Object id → the variable an input object (slider, dial, text entry) writes.
    pub(crate) input_vars: HashMap<String, String>,
    /// Object id → the time its timeline starts, ms.
    pub(crate) starts: HashMap<String, u32>,
    pub(crate) groups: Vec<Value>,
    /// Source group GUID → its rectangle (`loc`: l, t, r, b), for every group on the
    /// list being converted: a member that spills past its group was resized with
    /// the group, and only its state copies were updated.
    pub(crate) group_boxes: HashMap<String, (f32, f32, f32, f32)>,
    /// Object id → the interactive group the importer joined it to (state icons,
    /// checkbox boxes): the group holds the state, so triggers watch the group.
    pub(crate) group_of: HashMap<String, String>,
    pub(crate) pending_paths: Vec<PendingPath>,
    pub(crate) triggers: Vec<PendingTrigger<'a>>,
    /// Radio buttons by layer and button set (`radio@grpId`), as the interactive
    /// group that holds each one's state: selecting one clears the others.
    pub(crate) radio_sets: Vec<(Option<usize>, String, String)>,
    /// Converting a master's and layout's own objects: layout placeholders are
    /// left out and ids start with `m`, so they never meet a slide's ids.
    pub(crate) in_master: bool,
    /// Converting a layer layout's own objects onto a layer: its placeholders only
    /// shape the layer's objects and are not drawn.
    pub(crate) skip_placeholders: bool,
    /// The slide layout's placeholders by GUID: a slide object linked to one by a
    /// `ph@g` child takes the alignment it leaves unset (`not`) from it.
    /// Also by kind, keyed `type:<kind>`, where the layout has one of that kind.
    pub(crate) placeholders: HashMap<String, &'a Item>,
    /// While converting a layer on a layout of its own: that layout's master's
    /// placeholders by `ph@type`. A feedback text box takes its place and look.
    pub(crate) master_placeholders: HashMap<&'a str, &'a Item>,
    /// GUIDs of the base layer's objects that belong to a form question (its choice
    /// rows, lists, entry box, click areas): the question draws them, so they are not
    /// objects of their own.
    pub(crate) question_parts: HashSet<String>,
    counter: u32,
}

impl<'a> SlideCx<'a> {
    pub(crate) fn new(slide_no: usize, palette: &'a Palette, fonts: &'a Fonts) -> Self {
        Self {
            slide_no,
            palette,
            fonts,
            ids: HashMap::new(),
            scopes: HashMap::new(),
            present: HashSet::new(),
            paths: HashMap::new(),
            states: HashMap::new(),
            input_vars: HashMap::new(),
            starts: HashMap::new(),
            groups: Vec::new(),
            group_boxes: HashMap::new(),
            group_of: HashMap::new(),
            pending_paths: Vec::new(),
            triggers: Vec::new(),
            radio_sets: Vec::new(),
            in_master: false,
            skip_placeholders: false,
            placeholders: HashMap::new(),
            master_placeholders: HashMap::new(),
            question_parts: HashSet::new(),
            emphasis: HashMap::new(),
            counter: 0,
        }
    }

    /// Remember the ids as they stand for one surface, so a later surface's
    /// copies of the same source GUIDs do not steal this surface's references.
    pub(crate) fn snapshot_scope(&mut self, layer: Option<usize>) {
        self.scopes.insert(layer, self.ids.clone());
    }

    /// The id `source` has on `layer`'s surface, else the id it has anywhere
    /// on the slide (a layer id, named from the base layer, say).
    pub(crate) fn scoped_id(&self, layer: Option<usize>, source: &str) -> Option<&String> {
        self.scopes
            .get(&layer)
            .and_then(|m| m.get(source))
            .or_else(|| self.ids.get(source))
    }

    /// The path `guid` on `layer`'s surface, else any copy of it on the slide.
    pub(crate) fn path_ref(&self, layer: Option<usize>, guid: &str) -> Option<&(String, String)> {
        self.paths
            .get(&(layer, guid.to_string()))
            .or_else(|| self.paths.get(&(None, guid.to_string())))
            .or_else(|| {
                self.paths
                    .iter()
                    .find(|((_, g), _)| g == guid)
                    .map(|(_, v)| v)
            })
    }

    /// A fresh id on this slide (`{prefix}{n}`), remembered under `source` when given.
    pub(crate) fn new_id(&mut self, prefix: &str, source: Option<&str>) -> String {
        self.counter = self.counter.saturating_add(1);
        let m = if self.in_master { "m" } else { "" };
        let id = format!("{m}{prefix}{}", self.counter);
        if let Some(g) = source {
            self.ids.insert(g.to_string(), id.clone());
        }
        id
    }
}

/// Convert every object of one `shapeLst` (a slide's base layer or one layer).
pub(crate) fn surface<'a>(
    cx: &mut Ctx<'_>,
    scx: &mut SlideCx<'a>,
    shape_list: Option<&'a Item>,
    layer: Option<usize>,
) -> Vec<Value> {
    let mut out = Vec::new();
    let Some(list) = shape_list else { return out };
    let stored: Vec<&Item> = list.elements().take(cx.limits.max_objects).collect();
    let children = draw_order(&stored);
    let group_els: HashMap<&str, &Item> = children
        .iter()
        .filter(|e| e.local() == "group")
        .filter_map(|e| guid(e, "g").map(|g| (g, *e)))
        .collect();
    scx.group_boxes
        .extend(group_els.iter().map(|(g, e)| ((*g).to_string(), ltrb(e))));
    // Groups first, so members can name the group whatever order they are stored in.
    // CourseCraft groups do not nest: an outermost group becomes one group record with
    // its own entrance and exit, and every group inside it stands for that record.
    let mut inner: Vec<(&str, &str)> = Vec::new();
    for el in &children {
        let Some(g) = guid(el, "g").filter(|_| el.local() == "group") else {
            continue;
        };
        let top = outermost(g, &group_els);
        if top != g {
            inner.push((g, top));
            continue;
        }
        let id = scx.new_id("group", Some(g));
        let name = el.attr("name").unwrap_or_default().trim();
        let mut record = Map::new();
        record.insert("id".into(), json!(id));
        record.insert("name".into(), json!(clip(name, 200)));
        if let Some(anim) = el.child("animEffect") {
            for (key, field) in [("entr", "entrance"), ("exit", "exit")] {
                if let Some(a) = anim.child(key).and_then(first_child) {
                    record.insert(field.into(), animation(cx, scx, a));
                }
            }
        }
        scx.groups.push(Value::Object(record));
    }
    for (g, top) in inner {
        if let Some(id) = scx.ids.get(top).cloned() {
            scx.ids.insert(g.to_string(), id);
        }
    }
    // A group with click or hover triggers is one button: it takes the clicks,
    // and its members hover and become visited together, on a master as on a slide.
    let mut buttons: Vec<String> = Vec::new();
    for el in children.iter().filter(|e| e.local() == "group") {
        let pointer = trigger_list(el).any(|t| {
            t.first::<crate::model::Data>().is_some_and(|d| {
                matches!(
                    d.event,
                    Some(
                        crate::model::DataEvent::OnClick
                            | crate::model::DataEvent::OnMouseHover
                            | crate::model::DataEvent::OnHover
                    )
                )
            })
        });
        if !pointer {
            continue;
        }
        if let Some(id) = guid(el, "g").and_then(|g| scx.ids.get(g)).cloned()
            && !buttons.contains(&id)
        {
            buttons.push(id);
        }
    }
    for record in &mut scx.groups {
        let is_button = record
            .get("id")
            .and_then(Value::as_str)
            .is_some_and(|id| buttons.iter().any(|b| b == id));
        if let (true, Value::Object(r)) = (is_button, record) {
            r.insert("interactive".into(), json!(true));
        }
    }
    let first_trigger = scx.triggers.len();
    for el in children {
        if el.local() == "group" {
            let owner = guid(el, "g")
                .and_then(|g| scx.ids.get(g))
                .filter(|id| buttons.contains(id))
                .cloned();
            collect_triggers(scx, el, layer, owner);
            continue;
        }
        // A choice of a question's list is drawn by the player; its triggers (a click
        // that enables Submit, say) still run when the learner selects it. A check
        // box is a choice the same way when it belongs to a form question (a
        // multiple-response list made of check boxes); a free-standing one the
        // learner ticks is an ordinary object.
        let choice_part = guid(el, "g").is_some_and(|g| scx.question_parts.contains(g));
        if matches!(el.local(), "radio" | "checkBox")
            && el.attr("parentG").is_some()
            && (el.local() == "radio" || choice_part)
        {
            if let Some(g) = guid(el, "g") {
                for trig in trigger_list(el) {
                    scx.triggers.push(PendingTrigger {
                        layer,
                        owner: None,
                        choice: Some(g),
                        trig,
                    });
                }
            }
            continue;
        }
        if not_drawn(scx, el) {
            continue;
        }
        if let Some(mut obj) = object(cx, scx, layer, el) {
            inherit_group_animation(cx, scx, el, &group_els, &mut obj);
            let owner = obj.get("id").and_then(Value::as_str).map(str::to_string);
            collect_triggers(scx, el, layer, owner);
            let mut parts = state_icons(cx, scx, layer, el, &mut obj);
            if matches!(el.local(), "checkBox" | "radio") {
                parts.extend(super::checkbox::checkbox_box(cx, scx, el, &mut obj));
                if el.local() == "radio"
                    && let Some(set) = el.attr("grpId").filter(|s| !s.trim().is_empty())
                    && let Some(group) = obj
                        .get("id")
                        .and_then(Value::as_str)
                        .and_then(|id| scx.group_of.get(id))
                {
                    scx.radio_sets.push((layer, set.to_string(), group.clone()));
                }
            }
            out.push(obj);
            out.extend(parts);
        }
    }
    demote_buttons(scx, &buttons, &out, first_trigger);
    out
}

/// Elements a surface leaves out: a form question's parts, which the question draws,
/// and a layout's placeholders, which shape the slides made from it.
fn not_drawn(scx: &SlideCx<'_>, el: &Item) -> bool {
    guid(el, "g").is_some_and(|g| scx.question_parts.contains(g))
        || ((scx.in_master || scx.skip_placeholders) && matches!(el.local(), "ph" | "btnPh"))
}

/// Object kinds an interactive group may hold.
const BUTTON_MEMBERS: [&str; 8] = [
    "shape",
    "text",
    "image",
    "path",
    "button",
    "lottie",
    "timer",
    "progress_meter",
];

/// A group made a button that holds anything but drawn objects (a sound, an
/// input) cannot be one: it goes back to a plain group and its triggers, which
/// have no object to hang on, are reported and left out.
fn demote_buttons(scx: &mut SlideCx<'_>, buttons: &[String], objs: &[Value], first_trigger: usize) {
    for id in buttons {
        let fits = objs
            .iter()
            .filter(|o| o.get("group").and_then(Value::as_str) == Some(id.as_str()))
            .all(|o| {
                o.get("kind")
                    .and_then(|k| k.get("type"))
                    .and_then(Value::as_str)
                    .is_some_and(|t| BUTTON_MEMBERS.contains(&t))
            });
        if fits {
            continue;
        }
        for record in &mut scx.groups {
            if record.get("id").and_then(Value::as_str) == Some(id.as_str())
                && let Value::Object(r) = record
            {
                r.remove("interactive");
            }
        }
        for t in scx.triggers.iter_mut().skip(first_trigger) {
            if t.owner.as_deref() == Some(id.as_str()) {
                t.owner = None;
            }
        }
    }
}

/// Shapes a state draws beside its copy of the object (an icon inside a button,
/// say). The Normal state's become objects of their own on top of the object,
/// joined to it by an interactive group so they hover, click, hide and change
/// state as one; the same shape in each other state becomes that icon's state.
/// An object already in a group keeps its icons out. On a master the object, its
/// icons and their group stay on the master (see `masters::convert`).
fn state_icons(
    cx: &mut Ctx<'_>,
    scx: &mut SlideCx<'_>,
    layer: Option<usize>,
    el: &Item,
    obj: &mut Value,
) -> Vec<Value> {
    let Some(list) = el.child("stateLst") else {
        return Vec::new();
    };
    let shapes_of = |name: &str| {
        list.elements()
            .take(32)
            .find(|s| state_name(s.attr("name").unwrap_or_default()) == name)
            .and_then(|s| s.child("shapeLst"))
            // A group in a state only binds its members, which are listed beside it, and
            // states store it in different places: leaving it out lines the shapes up.
            .map(|l| {
                l.elements()
                    .filter(|e| e.local() != "group")
                    .take(16)
                    .collect::<Vec<_>>()
            })
    };
    let Some(normal) = shapes_of("normal").filter(|n| n.len() > 1) else {
        return Vec::new();
    };
    if obj.get("group").is_some() {
        cx.report.note(
            Some(scx.slide_no),
            NoteKind::Object,
            "icon inside a grouped object's state".to_string(),
        );
        return Vec::new();
    }
    let origin = |o: &Value, key: &str| {
        o.get("frame")
            .and_then(|f| f.get(key))
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
    };
    let (px, py) = (origin(obj, "x"), origin(obj, "y"));
    let others: Vec<(String, Vec<&Item>)> = list
        .elements()
        .take(32)
        .map(|s| state_name(s.attr("name").unwrap_or_default()))
        .filter(|n| !matches!(n.as_str(), "" | "normal" | "hidden"))
        .filter_map(|n| shapes_of(&n).map(|l| (n, l)))
        .collect();
    let mut icons = Vec::new();
    for (i, child) in normal.iter().enumerate().skip(1) {
        let Some(mut icon) = object(cx, scx, layer, child) else {
            continue;
        };
        if let Some(Value::Object(f)) = icon.get_mut("frame") {
            for (key, by) in [("x", px), ("y", py)] {
                let v = f.get(key).and_then(Value::as_f64).unwrap_or(0.0) + by;
                f.insert(key.into(), json!(v));
            }
        }
        let base_fill = icon
            .get("kind")
            .and_then(|k| k.get("fill"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let mut states = Vec::new();
        for (name, shapes) in &others {
            let Some(Some(c)) = shapes.get(i).and_then(|s| fill(s.child("bG"), scx.palette)) else {
                continue;
            };
            let hex = to_hex(c);
            if Some(hex.as_str()) != base_fill.as_deref() {
                states.push(json!({ "name": name, "fill": hex }));
            }
        }
        follow(obj, &mut icon);
        if let Value::Object(m) = &mut icon
            && !states.is_empty()
        {
            m.insert("states".into(), Value::Array(states));
        }
        icons.push(icon);
    }
    if !icons.is_empty() {
        join_group(scx, obj, &mut icons);
    }
    icons
}

/// Join `obj` and `parts` in a new interactive group whose shared state starts
/// where the object's did (hidden, say).
pub(crate) fn join_group(scx: &mut SlideCx<'_>, obj: &mut Value, parts: &mut [Value]) {
    let group = scx.new_id("group", None);
    let mut record = json!({ "id": group, "name": "", "interactive": true });
    if let (Some(state), Value::Object(r)) = (obj.get("initial_state"), &mut record) {
        r.insert("initial_state".into(), state.clone());
    }
    scx.groups.push(record);
    for o in std::iter::once(obj).chain(parts.iter_mut()) {
        if let Value::Object(m) = o {
            if let Some(id) = m.get("id").and_then(Value::as_str) {
                scx.group_of.insert(id.to_string(), group.clone());
            }
            m.insert("group".into(), json!(group));
        }
    }
}

/// The fields a part drawn for an object copies from it, so it shows, enters
/// and leaves with it.
pub(crate) fn follow(obj: &Value, part: &mut Value) {
    if let Value::Object(m) = part {
        for key in ["timing", "initial_state", "entrance", "exit"] {
            if let Some(v) = obj.get(key) {
                m.insert(key.into(), v.clone());
            }
        }
    }
}

/// The outermost group holding group `g` (itself when no group holds it). Bounded: a
/// malformed file may loop its parents.
pub(crate) fn outermost<'a>(g: &'a str, groups: &HashMap<&'a str, &'a Item>) -> &'a str {
    let mut top = g;
    for _ in 0..32 {
        match groups
            .get(top)
            .and_then(|e| guid(e, "parentG"))
            .filter(|p| *p != top && groups.contains_key(p))
        {
            Some(p) => top = p,
            None => break,
        }
    }
    top
}

/// Order a `shapeLst` for drawing, back to front. Group members are stored as
/// siblings naming their group in `parentG`, and `zOrder` counts within the parent,
/// so the order is a walk of the group tree with each level sorted by `zOrder`.
/// Elements the walk does not reach keep their stored order at the end.
fn draw_order<'a>(stored: &[&'a Item]) -> Vec<&'a Item> {
    let z = |e: &Item| {
        e.attr("zOrder")
            .and_then(|v| v.trim().parse::<i64>().ok())
            .unwrap_or(i64::MAX)
    };
    let groups: HashSet<&str> = stored
        .iter()
        .filter(|e| e.local() == "group")
        .filter_map(|e| guid(e, "g"))
        .collect();
    let mut roots: Vec<usize> = Vec::new();
    let mut members: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, e) in stored.iter().enumerate() {
        match guid(e, "parentG").filter(|p| groups.contains(p) && guid(e, "g") != Some(*p)) {
            Some(p) => members.entry(p).or_default().push(i),
            None => roots.push(i),
        }
    }
    let by_z = |list: &mut Vec<usize>| {
        list.sort_by_key(|i| stored.get(*i).map_or(i64::MAX, |e| z(e)));
    };
    by_z(&mut roots);
    for list in members.values_mut() {
        by_z(list);
    }
    let mut seen = vec![false; stored.len()];
    let mut out = Vec::with_capacity(stored.len());
    // Depth-first, with an explicit stack so hostile nesting cannot overflow it.
    let mut stack: Vec<usize> = roots.into_iter().rev().collect();
    while let Some(i) = stack.pop() {
        let (Some(e), Some(done)) = (stored.get(i), seen.get_mut(i)) else {
            continue;
        };
        if std::mem::replace(done, true) {
            continue;
        }
        out.push(*e);
        if e.local() == "group"
            && let Some(list) = guid(e, "g").and_then(|g| members.get(g))
        {
            stack.extend(list.iter().rev());
        }
    }
    for (e, done) in stored.iter().zip(&seen) {
        if !done {
            out.push(*e);
        }
    }
    out
}

fn collect_triggers<'a>(
    scx: &mut SlideCx<'a>,
    el: &'a Item,
    layer: Option<usize>,
    owner: Option<String>,
) {
    for trig in trigger_list(el) {
        scx.triggers.push(PendingTrigger {
            layer,
            owner: owner.clone(),
            choice: None,
            trig,
        });
    }
}

/// Elements that belong to a question and are converted with it (or dropped with it):
/// the interaction and the radio buttons of its choice list, which name it as parent.
/// A radio button placed freely on the slide (a freeform question's) is an object.
fn is_question_part(el: &Item) -> bool {
    let name = el.local();
    name.ends_with("Intr") || (name == "radio" && el.attr("parentG").is_some())
}

fn object(
    cx: &mut Ctx<'_>,
    scx: &mut SlideCx<'_>,
    layer: Option<usize>,
    el: &Item,
) -> Option<Value> {
    let name = el.local();
    if is_question_part(el) {
        // Questions are read by the slide (convert.rs); their parts never become objects.
        return None;
    }
    if is_motion_path(name) {
        motion_path(cx, scx, layer, el);
        return None;
    }
    let kind = match name {
        "textBox" if draws_box(scx, el) => boxed_text(cx, scx, el),
        "textBox" | "ph" | "intrTitleTextBox" => text_kind(scx, el)?,
        "feedbackTextBox" => feedback_title(cx, text_kind(scx, el)?),
        "pic" | "char" | "svgimage" => image_kind(cx, scx, el)?,
        "sound" | "tts" | "aisound" => media_kind(cx, scx, el, "audio")?,
        "video" => media_kind(cx, scx, el, "video")?,
        "textEntry" => text_entry_kind(cx, scx, el)?,
        "slider" => slider_kind(cx, scx, el)?,
        "dial" => dial_kind(cx, scx, el)?,
        "checkBox" | "radio" => super::checkbox::label_kind(cx, scx, el),
        "line" | "arrow" => line_kind(scx, el),
        "origOvalCallout" => {
            // A bubble holding text becomes the model's oval callout shape, which
            // carries its text; a blank one keeps the exact path outline.
            if rich(scx, el).is_none_or(|t| t.is_blank())
                && let Some((kind, frame)) = oval_callout(scx, el)
            {
                let mut obj = finish(cx, scx, el, kind);
                if let Value::Object(m) = &mut obj {
                    m.insert("frame".into(), frame);
                }
                return Some(obj);
            }
            shape_kind(cx, scx, el, "callout_oval")
        }
        "table" => super::tables::table_kind(cx, scx, el)?,
        "importedVector" | "freeForm" => match vector_kind(scx, el) {
            Some(kind) => kind,
            None => {
                let what = readable_kind(name);
                cx.report.note(
                    Some(scx.slide_no),
                    NoteKind::Object,
                    format!("{what} object"),
                );
                return None;
            }
        },
        // An invisible click area: a transparent rectangle that still takes clicks.
        "clkAreaRect" => json!({ "type": "shape", "shape": "rectangle", "fill": "#00000000" }),
        "clkAreaOval" => json!({ "type": "shape", "shape": "ellipse", "fill": "#00000000" }),
        "btnPh" if rich(scx, el).is_none_or(|t| t.is_blank()) => return None,
        _ => match shape_name(el) {
            Some(shape) => shape_kind(cx, scx, el, &shape),
            None => {
                let what = readable_kind(name);
                cx.report.note(
                    Some(scx.slide_no),
                    NoteKind::Object,
                    format!("{what} object"),
                );
                return None;
            }
        },
    };
    Some(finish(cx, scx, el, kind))
}

/// A shape or picture drawn mirrored keeps `loc` with its sides swapped: sets
/// `flip_h` / `flip_v`, and turns the rotation round to match the model's order.
fn mirror(obj: &mut Map<String, Value>, el: &Item, place: &Item) {
    let mirrors = matches!(
        obj.get("kind")
            .and_then(|k| k.get("type"))
            .and_then(Value::as_str),
        Some("shape" | "image" | "path")
    );
    if mirrors {
        let (l, t, r, b) = ltrb(place);
        // A picture's crop mirrors it with a negative scale (often beside the swap).
        let (_, crop_h, crop_v) = crop(el, None);
        let (flip_h, flip_v) = (l > r || crop_h, t > b || crop_v);
        if flip_h {
            obj.insert("flip_h".into(), json!(true));
        }
        if flip_v {
            obj.insert("flip_v".into(), json!(true));
        }
        // Storyline mirrors the object in its own axes and then turns it; the
        // model turns it and then mirrors it on screen. With one mirror that is
        // the same as turning the other way.
        if flip_h != flip_v
            && let Some(r) = obj.get("rotation").and_then(Value::as_f64)
        {
            obj.insert("rotation".into(), json!((360.0 - r) % 360.0));
        }
    }
}

/// The common fields every object carries, around an already-built `kind`.
/// Audio started by a trigger plays to its own end, as in Storyline. Its bar is only as
/// long as the clip, and audio draws nothing, so an `end_ms` would only stop it when the
/// slide clock got there: a click a few seconds into the slide cut the clip short.
fn drop_triggered_audio_end(obj: &serde_json::Map<String, Value>, timing: &mut Option<Value>) {
    let triggered_audio = obj.get("kind").is_some_and(|k| {
        k.get("type").and_then(Value::as_str) == Some("audio")
            && k.get("autoplay").and_then(Value::as_bool) == Some(false)
    });
    if triggered_audio && let Some(Value::Object(m)) = timing.as_mut() {
        m.remove("end_ms");
        if m.is_empty() {
            *timing = None;
        }
    }
}

/// Storyline stretches a picture or video to its `loc`, whatever the media's
/// own proportions: set `stretch` on those.
fn mark_stretch(obj: &mut Map<String, Value>) {
    let stretches = matches!(
        obj.get("kind")
            .and_then(|k| k.get("type"))
            .and_then(Value::as_str),
        Some("image" | "video")
    );
    if stretches {
        obj.insert("stretch".into(), json!(true));
    }
}

fn finish(cx: &mut Ctx<'_>, scx: &mut SlideCx<'_>, el: &Item, mut kind: Value) -> Value {
    apply_normal_state(scx, el, &mut kind);
    let id = scx.new_id("obj", guid(el, "g"));
    let mut obj = Map::new();
    obj.insert("id".into(), json!(id));
    let name = el.attr("name").unwrap_or_default();
    if !name.is_empty() {
        obj.insert("name".into(), json!(clip(name, 200)));
    }
    if let Some(var) = kind.get("variable").and_then(Value::as_str) {
        scx.input_vars.insert(id.clone(), var.to_string());
    }
    obj.insert("kind".into(), kind);
    // A feedback text box the author never moved or resized sits where its master's
    // placeholder of the same kind does; its own place is not kept up to date.
    let place = if el.local() == "feedbackTextBox" && !own_place(el) {
        master_placeholder(scx, el).unwrap_or(el)
    } else {
        el
    };
    obj.insert("frame".into(), placed_frame(scx, el, place));
    let mut timing = timing(el);
    // The entrance the object plays is its own, else its layout placeholder's;
    // either may play by paragraph (`lvl="txt…"`), and the paragraphs and their
    // starts are the object's own either way.
    let ph = placeholder(scx, el);
    let by_paragraph = [Some(el), ph]
        .into_iter()
        .flatten()
        .find_map(|e| e.child("animEffect")?.child("entr").and_then(first_child))
        .and_then(|e| e.attr("lvl"))
        .is_some_and(|l| l.starts_with("txt"));
    // An entrance played by paragraph starts when the first paragraph does, earlier
    // or later than the object's own start: the published player shows the object
    // with its first paragraph.
    if by_paragraph && let Some(first) = paragraph_start(el) {
        let t = timing.get_or_insert_with(|| json!({}));
        if let Value::Object(m) = t {
            if first > 0 {
                m.insert("start_ms".into(), json!(first));
            } else {
                m.remove("start_ms");
            }
        }
    }
    drop_triggered_audio_end(&obj, &mut timing);
    if let Some(t) = timing {
        if let Some(start) = t.get("start_ms").and_then(Value::as_u64) {
            scx.starts
                .insert(id.clone(), u32::try_from(start).unwrap_or(u32::MAX));
        }
        obj.insert("timing".into(), t);
    }
    if let Some(r) = num_f32(el, "rot").filter(|r| *r > 0.0 && *r < 360.0) {
        obj.insert("rotation".into(), json!(r));
    }
    mirror(&mut obj, el, place);
    mark_stretch(&mut obj);
    let turn = |key: &str| obj.get(key).and_then(Value::as_bool) == Some(true);
    let frame_turn = (
        obj.get("rotation").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        turn("flip_h"),
        turn("flip_v"),
    );
    if let Some(sh) = shadow(el.child("bG"), scx.palette, frame_turn) {
        obj.insert("shadow".into(), sh);
    }
    // An object without an entrance or exit of its own plays its layout
    // placeholder's (found above, for the by-paragraph decision).
    for (key, field) in [("entr", "entrance"), ("exit", "exit")] {
        let effect = [Some(el), ph]
            .into_iter()
            .flatten()
            .find_map(|e| e.child("animEffect")?.child(key).and_then(first_child));
        if let Some(a) = effect {
            obj.insert(field.into(), animation(cx, scx, a));
        }
    }
    play_by_paragraph(&mut obj, el, by_paragraph);
    // Emphasis effects wait on the object for an Emphasize trigger to play them.
    if let (Some(shape), Some(list)) = (
        guid(el, "g"),
        el.child("animEffect").and_then(|a| a.child("emphAnims")),
    ) {
        for e in list.elements() {
            if let Some(anim) = guid(e, "g") {
                scx.emphasis.insert(
                    (shape.to_owned(), anim.to_owned()),
                    crate::import::timeline::emphasis(e),
                );
            }
        }
    }
    if let Some(group) = guid(el, "parentG").and_then(|g| scx.ids.get(g))
        && scx
            .groups
            .iter()
            .any(|r| r.get("id").and_then(Value::as_str) == Some(group.as_str()))
    {
        obj.insert("group".into(), json!(group));
    }
    let mut states = states(scx, el, &obj);
    state_pictures(cx, scx, el, &obj, &mut states);
    if !states.is_empty() {
        let names: Vec<String> = states
            .iter()
            .filter_map(|s| s.get("name").and_then(Value::as_str).map(str::to_string))
            .collect();
        scx.states.insert(id.clone(), names);
        obj.insert("states".into(), Value::Array(states));
    }
    if hidden_on_timeline(el) {
        // The eye on the timeline: hidden while editing and left out of the player.
        obj.insert("editor_hidden".into(), json!(true));
        obj.insert("initial_state".into(), json!("hidden"));
    } else if let Some(initial) = el.attr("initState").filter(|s| !s.is_empty()) {
        let initial = state_name(initial);
        if initial == "hidden" || scx.states.get(&id).is_some_and(|n| n.contains(&initial)) {
            obj.insert("initial_state".into(), json!(initial));
        }
    }
    Value::Object(obj)
}

pub(crate) fn clip(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

fn readable_kind(name: &str) -> &str {
    match name {
        "freeForm" => "freeform shape",
        "importedVector" => "vector graphic",
        "table" => "table",
        "clkAreaRect" | "clkAreaOval" => "hotspot",
        "checkBox" => "checkbox",
        "webObject" | "web" => "web",
        other => other,
    }
}

/// Text padding from `bounds`, the text area inside the object (`textMargin` plus
/// `margins`, with `-1` margins already resolved to the defaults), as distances
/// from the object's edges in slide pixels. `None` when it is missing or does not
/// fit inside the object.
pub(crate) fn text_insets(el: &Item) -> Option<Value> {
    let loc = el.first::<Loc>()?;
    let b = el.first::<Bounds>()?;
    let w = (n_f32(&loc.r)? - n_f32(&loc.l)?).abs();
    let h = (n_f32(&loc.b)? - n_f32(&loc.t)?).abs();
    let (mut l, mut t, mut r, mut bt) = (n_f32(&b.l)?, n_f32(&b.t)?, n_f32(&b.r)?, n_f32(&b.b)?);
    // In a mirrored object (`loc` sides swapped) the text bounds are measured
    // from the far side, so they run negative; the text itself is not mirrored.
    if n_f32(&loc.l)? > n_f32(&loc.r)? {
        (l, r) = (l + w, r + w);
    }
    if n_f32(&loc.t)? > n_f32(&loc.b)? {
        (t, bt) = (t + h, bt + h);
    }
    let mut ins = [l, t, w - r, h - bt];
    stale_far_sides(el, &mut ins);
    // Text measured a pixel or two past its box (a line taller than the box) still
    // keeps its other margins.
    for v in &mut ins {
        if (-4.0..0.0).contains(v) {
            *v = 0.0;
        }
    }
    let ok = ins
        .iter()
        .all(|v| v.is_finite() && (0.0..=2_000.0).contains(v))
        && l + (w - r) < w
        && t + (h - bt) < h;
    let round = |v: f32| (v * 10.0).round() / 10.0;
    ok.then(|| {
        json!({ "left": round(ins[0]), "top": round(ins[1]), "right": round(ins[2]), "bottom": round(ins[3]) })
    })
}

/// Corrects the right and bottom insets of `bounds` measured before the object
/// was resized. `bounds` is `textMargin` plus `margins`; when its left (top) side
/// still matches those but its right (bottom) does not, the far side is stale and
/// the margins give it. A shape's own text area moves both sides, so it is kept.
fn stale_far_sides(el: &Item, ins: &mut [f32; 4]) {
    let Some(tm) = el.child("textMargin") else {
        return;
    };
    let margins = el.child("margins");
    let side = |name: &str| {
        let m = tm.attr(name).and_then(|v| v.parse::<f32>().ok())?;
        let extra = margins
            .and_then(|e| e.attr(name))
            .and_then(|v| v.parse::<f32>().ok())
            .unwrap_or(0.0);
        let v = m + extra;
        (m >= 0.0 && v.is_finite()).then_some(v)
    };
    for (near, far, ni, fi) in [("l", "r", 0, 2), ("t", "b", 1, 3)] {
        if let (Some(n), Some(f)) = (side(near), side(far))
            && (ins[ni] - n).abs() < 0.5
            && (ins[fi] - f).abs() >= 0.5
        {
            ins[fi] = f;
        }
    }
}

/// `loc@l,t,r,b`, unset sides read as 0.
pub(crate) fn ltrb(el: &Item) -> (f32, f32, f32, f32) {
    let loc = el.first::<Loc>();
    let get = |side: fn(&Loc) -> Option<f32>| loc.and_then(side).unwrap_or(0.0);
    (
        get(|l| n_f32(&l.l)),
        get(|l| n_f32(&l.t)),
        get(|l| n_f32(&l.r)),
        get(|l| n_f32(&l.b)),
    )
}

/// The size the player draws an object at when a group resize left its own `loc`
/// behind. Resizing a group updates the group and each member's state copies, but
/// not always the member's own `loc` or text margins. When the object spills past
/// its group by more than a pixel while its Normal state copy fits inside, the
/// copy's size is the drawn one. `None` otherwise: an object outside a group, or
/// one that agrees with its group, keeps its own `loc`.
pub(crate) fn resized_size(scx: &SlideCx<'_>, el: &Item) -> Option<(f32, f32)> {
    let (gl, gt, gr, gb) = *guid(el, "parentG").and_then(|g| scx.group_boxes.get(g))?;
    let copy = normal_copy(el)?;
    let (l, t, r, b) = ltrb(el);
    let (x, y) = (l.min(r), t.min(b));
    let (w, h) = ((r - l).abs(), (b - t).abs());
    let (cl, ct, cr, cb) = ltrb(copy);
    let (cw, ch) = ((cr - cl).abs(), (cb - ct).abs());
    let (gx1, gy1) = (gr.max(gl), gb.max(gt));
    let spills = x + w > gx1 + 1.0 || y + h > gy1 + 1.0;
    let fits = x + cw <= gx1 + 1.0 && y + ch <= gy1 + 1.0;
    let differs = (w - cw).abs() >= 1.0 || (h - ch).abs() >= 1.0;
    let sane = cw.is_finite() && ch.is_finite() && cw >= 1.0 && ch >= 1.0;
    (spills && fits && differs && sane)
        .then_some((cw.min(MAX_OBJECT_FRAME_SIZE), ch.min(MAX_OBJECT_FRAME_SIZE)))
}

/// The first shape in an object's Normal state, the copy the player draws.
pub(crate) fn normal_copy(el: &Item) -> Option<&Item> {
    el.child("stateLst")?
        .elements()
        .take(32)
        .find(|s| state_name(s.attr("name").unwrap_or_default()) == "normal")?
        .child("shapeLst")
        .and_then(first_child)
}

/// The frame of `place`, at the size the player draws `el` when a group resize left
/// its own `loc` behind (see `resized_size`).
fn placed_frame(scx: &SlideCx<'_>, el: &Item, place: &Item) -> Value {
    let mut place_frame = frame(place);
    if let Some((w, h)) = resized_size(scx, el)
        && let Value::Object(f) = &mut place_frame
    {
        f.insert("w".into(), json!(w));
        f.insert("h".into(), json!(h));
    }
    place_frame
}

/// The object's rectangle from `loc` (absolute slide pixels).
pub(crate) fn frame(el: &Item) -> Value {
    let (l, t, r, b) = ltrb(el);
    let w = (r - l).abs().clamp(1.0, MAX_OBJECT_FRAME_SIZE);
    let h = (b - t).abs().clamp(1.0, MAX_OBJECT_FRAME_SIZE);
    json!({ "x": l.min(r), "y": t.min(b), "w": w, "h": h })
}

pub(crate) fn rich(scx: &SlideCx<'_>, el: &Item) -> Option<RichText> {
    rich_at(scx, el, 0)
}

/// [`rich`], following at most one placeholder link for the style of plain text.
fn rich_at(scx: &SlideCx<'_>, el: &Item, depth: u8) -> Option<RichText> {
    // Text that sets no look of its own takes its placeholder's; a drawn shape's
    // takes the shape's own text colour (`bG › foreClr`). Buttons keep their own
    // look, which their states set.
    let mut base = placeholder_style(scx, el, depth);
    if !is_text_box(el)
        && !is_button(el)
        && !base.contains_key("color")
        && let Some(c) = el
            .child("bG")
            .and_then(|bg| bg.child("foreClr"))
            .and_then(|c| resolve(c.items(), scx.palette))
    {
        base.insert("color".into(), json!(to_hex(c)));
    }
    // A button whose text, placeholder and defaults set no size draws it at
    // 11 pt in the published player, not at Normal Text's size.
    if is_button(el) && !base.contains_key("size") {
        base.insert("size".into(), json!(BUTTON_TEXT_PX));
    }
    // Normal Text's spacing reaches text boxes and placeholders, not drawn shapes.
    let normal = is_text_box(el);
    let own = el
        .child("parLst")
        .and_then(|pl| text::read_paragraphs_on(pl, scx.palette, scx.fonts, &base, normal))
        .filter(|t| !t.is_blank())
        .or_else(|| {
            // `fmtText` counts only where there is no `text`: a blank `text` is
            // "no text" in the player, beside a stale `fmtText` left from an
            // earlier label.
            let field = if el.child("text").is_some() {
                "text"
            } else {
                "fmtText"
            };
            el.child(field)
                .and_then(|f| text::read_on(&f.text(), scx.palette, scx.fonts, &base, normal))
                .filter(|t| !t.is_blank())
        });
    if own.is_some() {
        return own;
    }
    // Text typed into a layout placeholder may be stored as plain text only; it
    // takes the placeholder's look (the style of the placeholder's own sample text).
    let plain = el.child_text("plain")?;
    let plain = plain.trim();
    if plain.is_empty() {
        return None;
    }
    Some(RichText {
        text: plain.chars().take(MAX_PLAIN_TEXT).collect(),
        style: base,
        runs: Vec::new(),
        paragraphs: Vec::new(),
        style_key: None,
    })
}

/// The look `el`'s layout placeholder gives its text: the style of the
/// placeholder's sample text, then its `defaults`. Empty past the first link.
fn placeholder_style(scx: &SlideCx<'_>, el: &Item, depth: u8) -> Map<String, Value> {
    if depth > 0 {
        return Map::new();
    }
    // The master's placeholder of the same kind first, then the layout's on top.
    let mut style = Map::new();
    for ph in [master_placeholder(scx, el), placeholder(scx, el)]
        .into_iter()
        .flatten()
    {
        if let Some(t) = rich_at(scx, ph, depth.saturating_add(1)) {
            style.extend(t.style);
        }
        if let Some(defaults) = ph.child("defaults") {
            style.extend(text::defaults_style(defaults, scx.palette, scx.fonts));
        }
    }
    style
}

/// Whether the author moved or resized an object made from a placeholder
/// (`@state` bits `0x100` and `0x200`), so its own place counts.
fn own_place(el: &Item) -> bool {
    el.attr("state")
        .and_then(|s| s.trim().parse::<u32>().ok())
        .is_some_and(|bits| bits & 0x300 != 0)
}

/// The master placeholder of the same kind (`ph@type`) as `el`'s layout
/// placeholder, while a layer on a layout of its own is converted.
fn master_placeholder<'a>(scx: &SlideCx<'a>, el: &Item) -> Option<&'a Item> {
    if scx.master_placeholders.is_empty() {
        return None;
    }
    let kind = el.child("ph").and_then(|p| p.attr("type"))?;
    scx.master_placeholders.get(kind).copied()
}

/// Whether `el` is a text box (or a placeholder or feedback text box) rather than
/// a drawn shape: its text starts from Normal Text, left aligned, and its
/// `foreClr` does not colour it.
fn is_text_box(el: &Item) -> bool {
    matches!(
        el.local(),
        "textBox" | "ph" | "feedbackTextBox" | "intrTitleTextBox"
    )
}

fn is_button(el: &Item) -> bool {
    matches!(el.local(), "btn" | "btnPh" | "feedBackBtn" | "rsltBtn")
}

/// Text size of a button that sets none anywhere: 11 pt in slide px.
const BUTTON_TEXT_PX: f64 = 14.7;

/// Longest plain-only text kept from one object.
const MAX_PLAIN_TEXT: usize = 10_000;

/// The layout placeholder `el` is made from, when it names one.
pub(crate) fn placeholder<'a>(scx: &SlideCx<'a>, el: &Item) -> Option<&'a Item> {
    let ph = el.child("ph")?;
    guid(ph, "g")
        .and_then(|g| scx.placeholders.get(g))
        .or_else(|| {
            let kind = ph.attr("type").filter(|k| !k.is_empty())?;
            scx.placeholders.get(&format!("type:{kind}"))
        })
        .copied()
}

/// `el`'s own value for `key`, else its placeholder's when `el` leaves it unset (`not`).
fn own_or_placeholder<'e>(el: &'e Item, ph: Option<&'e Item>, key: &str) -> Option<&'e str> {
    let set = |v: &&str| !v.is_empty() && *v != "not";
    el.attr(key)
        .filter(set)
        .or_else(|| ph.and_then(|p| p.attr(key)).filter(set))
}

fn valign(el: &Item, ph: Option<&Item>) -> Option<&'static str> {
    match own_or_placeholder(el, ph, "vertAlign")? {
        "t" => Some("top"),
        "m" | "ctr" => Some("middle"),
        "b" => Some("bottom"),
        _ => None,
    }
}

/// The element's own horizontal alignment, used when its paragraphs set none.
/// Unset on both (`not`), the placeholder's default (`defHorzAlign`) applies: a
/// feedback title left unset is centred like its layout's title.
fn halign(el: &Item, ph: Option<&Item>) -> Option<&'static str> {
    let placeholder_default = || {
        ph.and_then(|p| p.attr("defHorzAlign"))
            .filter(|v| !v.is_empty() && *v != "not")
    };
    match own_or_placeholder(el, ph, "horzAlign").or_else(placeholder_default)? {
        "l" => Some("left"),
        "c" | "ctr" => Some("center"),
        "r" => Some("right"),
        _ => None,
    }
}

/// Whether a text box keeps each paragraph on one line, as the published player
/// draws it: `wrap="false"`, or `wrap="none"` unless the box grows to fit its
/// text (`autoFit="resize"`). `autoFit="def"` takes its layout placeholder's: a
/// body placeholder set to resize wraps.
/// A placeholder (or a feedback or interaction title box) is a text box here
/// too: filled from one on a slide, it keeps its one line. Shapes always wrap.
fn no_wrap(el: &Item, ph: Option<&Item>) -> bool {
    let auto_fit = || match el.attr("autoFit") {
        Some("def") | None => ph.and_then(|p| p.attr("autoFit")),
        own => own,
    };
    is_text_box(el)
        && match el.attr("wrap") {
            Some("false") => true,
            Some("none") => auto_fit() != Some("resize"),
            _ => false,
        }
}

pub(crate) fn styled(mut t: RichText, el: &Item, ph: Option<&Item>) -> Map<String, Value> {
    if let Some(v) = valign(el, ph) {
        t.style.insert("valign".into(), json!(v));
    }
    if !t.style.contains_key("align")
        && let Some(a) = halign(el, ph)
    {
        t.style.insert("align".into(), json!(a));
    }
    if let Some(i) = text_insets(el) {
        t.style.insert("insets".into(), i);
    }
    if no_wrap(el, ph) {
        t.style.insert("wrap".into(), json!(false));
    }
    let mut m = Map::new();
    m.insert("text".into(), json!(t.text));
    m.insert("style".into(), Value::Object(t.style));
    if !t.runs.is_empty() {
        m.insert("runs".into(), Value::Array(t.runs));
    }
    if !t.paragraphs.is_empty() {
        m.insert("paragraphs".into(), Value::Array(t.paragraphs));
    }
    m
}

fn text_kind(scx: &SlideCx<'_>, el: &Item) -> Option<Value> {
    let t = rich(scx, el)?;
    let linked = t.style_key.as_deref().and_then(super::text::builtin_id);
    let mut m = styled(t, el, placeholder(scx, el));
    m.insert("type".into(), json!("text"));
    if let Some(id) = linked {
        m.insert("text_style".into(), json!(id));
    }
    Some(Value::Object(m))
}

/// Whether a text box draws a box behind its text: a visible fill or an outline.
fn draws_box(scx: &SlideCx<'_>, el: &Item) -> bool {
    let bg = el.child("bG");
    matches!(box_fill(scx, el), Some(Some(c)) if c.a > 0) || outline(bg, scx.palette).is_some()
}

/// A text box's own fill, else its layout placeholder's when it sets none: a
/// title typed into a placeholder with a coloured box keeps the box.
fn box_fill(scx: &SlideCx<'_>, el: &Item) -> Option<Option<Rgba>> {
    fill(el.child("bG"), scx.palette)
        .or_else(|| fill(placeholder(scx, el)?.child("bG"), scx.palette))
}

/// A text box that draws a box: a rectangle carrying the text, as a text object
/// has no fill. Text boxes align their text to the top unless they say otherwise.
fn boxed_text(cx: &mut Ctx<'_>, scx: &SlideCx<'_>, el: &Item) -> Value {
    let mut kind = shape_kind(cx, scx, el, "rectangle");
    if fill(el.child("bG"), scx.palette).is_none()
        && let Some(Some(c)) = box_fill(scx, el)
    {
        kind["fill"] = json!(to_hex(c));
    }
    if valign(el, placeholder(scx, el)).is_none()
        && let Some(Value::Object(style)) = kind.pointer_mut("/text/style")
    {
        style.insert("valign".into(), json!("top"));
    }
    kind
}

/// A feedback layer's title still holding the player's built-in English text
/// ("Correct", "Incorrect", "Thank you") shows the player's string for it, in the
/// course language.
fn feedback_title(cx: &Ctx<'_>, mut kind: Value) -> Value {
    let key = match kind.get("text").and_then(Value::as_str).map(str::trim) {
        Some("Correct") => "KnownPlayerString.CorrectFeedbackTitle",
        Some("Incorrect") => "KnownPlayerString.IncorrectFeedbackTitle",
        Some("Thank you") => "KnownPlayerString.ThankYouFeedbackTitle",
        _ => return kind,
    };
    if kind.get("runs").is_none()
        && let Some(text) = cx
            .player_strings
            .get(key)
            .map(|t| t.trim())
            .filter(|t| !t.is_empty())
    {
        kind["text"] = json!(text);
    }
    kind
}

/// An outer shadow from `bG › shdw`. `preset@mode` is the shadow in effect:
/// `off…` modes cast one, offset by `@dist` slide pixels along `@angle` (degrees,
/// clockwise from the right) and blurred by `@blur`; `noShdw`, `cstm` (with unset
/// values) and the inner `in…` modes cast none here.
///
/// The published player casts it in slide space, while CourseCraft turns a shadow
/// with its object: the offset is undone through the object's `(rotation, flip_h,
/// flip_v)` so it lands where it did.
fn shadow(bg: Option<&Item>, palette: &Palette, turn: (f32, bool, bool)) -> Option<Value> {
    let sh = bg?.child("shdw")?;
    let mode = sh.child("preset")?.attr("mode")?;
    if !mode.starts_with("off") {
        return None;
    }
    let num = |name: &str| num_f32(sh, name).filter(|v| v.is_finite() && v.abs() < 1.0e6);
    let dist = num("dist").unwrap_or(0.0).clamp(0.0, 200.0);
    let angle = num("angle").unwrap_or(45.0).to_radians();
    let blur = num("blur").unwrap_or(0.0).clamp(0.0, 100.0);
    let color = resolve(sh.items(), palette).unwrap_or(Rgba::BLACK);
    let round = |v: f32| (v * 100.0).round() / 100.0;
    // On screen the object is rotated, then mirrored: mirror back, then turn back.
    let (rotation, flip_h, flip_v) = turn;
    let mut x = dist * angle.cos();
    let mut y = dist * angle.sin();
    if flip_h {
        x = -x;
    }
    if flip_v {
        y = -y;
    }
    let back = (-rotation).to_radians();
    let (x, y) = (
        x * back.cos() - y * back.sin(),
        x * back.sin() + y * back.cos(),
    );
    Some(json!({
        "color": to_hex(color),
        "offset_x": round(x),
        "offset_y": round(y),
        "blur": round(blur),
    }))
}

/// The CourseCraft shape for an element, by its element name (and `prstGeom` child).
fn shape_name(el: &Item) -> Option<String> {
    let tag = el.local();
    let ooxml = match tag {
        "btn" | "btnPh" | "feedBackBtn" | "rsltBtn" | "roundRect" => "roundRect",
        "oval" => "ellipse",
        "star" => "star5",
        "pentagonArrow" => "homePlate",
        "rectCallout" => "wedgeRectCallout",
        "roundRectCallout" | "origRoundRectCallout" => "wedgeRoundRectCallout",
        "multiply" => "mathMultiply",
        "minus" => "mathMinus",
        "snipSingleCorner" => "snip1Rect",
        "snipSameSideCorner" => "snip2SameRect",
        "snipDiagCorner" => "snip2DiagRect",
        // Rounded top corners, square bottom: an arch or a tab.
        "roundSameSideCorner" => "round2SameRect",
        other => other,
    };
    let kind = shape_kind_for_ooxml(ooxml)?;
    serde_json::to_value(kind)
        .ok()?
        .as_str()
        .map(str::to_string)
}

/// `solidFill` / `noFill` / `gradFill` in `bG`: `Some(None)` is "no fill", `None` is
/// "not set here" (inherit the default).
pub(crate) fn fill(bg: Option<&Item>, palette: &Palette) -> Option<Option<Rgba>> {
    let bg = bg?;
    if bg.child("noFill").is_some() {
        return Some(None);
    }
    if let Some(solid) = bg.child("solidFill") {
        // An empty `<clr />` is the theme's default fill, `accent1`: the published
        // player draws it so.
        let default = solid
            .child("clr")
            .is_some_and(|clr| clr.elements().next().is_none());
        return Some(resolve(solid.items(), palette).or(default.then(|| palette.accent())));
    }
    if let Some(grad) = bg.child("gradFill") {
        // Where one colour must do, a gradient is its first stop.
        return Some(gradient_stops(grad, palette).first().map(|(_, c)| *c));
    }
    None
}

/// Stops read from a `gradFill`, at most this many before thinning (hostile input).
const MAX_READ_STOPS: usize = 1_000;

/// A gradient's stops as (position in `0..=1`, colour), sorted by position. A stop
/// without a finite `pos` or a readable colour is dropped.
fn gradient_stops(grad: &Item, palette: &Palette) -> Vec<(f32, Rgba)> {
    let mut stops: Vec<(f32, Rgba)> = grad
        .child("stops")
        .map(|list| {
            list.children("stop")
                .take(MAX_READ_STOPS)
                .filter_map(|s| {
                    let pos = num(s, "pos").filter(|p| p.is_finite())?;
                    let color = resolve(s.items(), palette)?;
                    Some(((pos / 100.0).clamp(0.0, 1.0) as f32, color))
                })
                .collect()
        })
        .unwrap_or_default();
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    stops
}

/// Keep at most `max` stops: the first, the last and evenly spaced ones between.
fn thin_stops<T: Copy>(stops: &[T], max: usize) -> Vec<T> {
    let n = stops.len();
    if n <= max || max < 2 {
        return stops.iter().take(max).copied().collect();
    }
    let (last, span) = (n.saturating_sub(1), max.saturating_sub(1));
    (0..max)
        .filter_map(|i| {
            // The nearest stop to an even spacing: `round(i × last / span)`.
            let at = i.saturating_mul(last).saturating_add(span / 2) / span;
            stops.get(at).copied()
        })
        .collect()
}

/// A `gradFill` in `bG` (or a slide's `bg`) as a `fill_style` linear gradient, with a
/// note to report when its `@type` is not `lin` (drawn linear all the same). `None`
/// without a gradient or with fewer than two usable stops.
pub(crate) fn gradient(bg: Option<&Item>, palette: &Palette) -> Option<(Value, Option<String>)> {
    let grad = bg?.child("gradFill")?;
    let stops = gradient_stops(grad, palette);
    if stops.len() < 2 {
        return None;
    }
    let stops = thin_stops(&stops, coursecraft_course::MAX_GRADIENT_STOPS);
    // Degrees clockwise from left to right, as PowerPoint; the "not set" sentinel
    // (±3.4E+38) reads as top to bottom.
    let angle = num(grad, "angle")
        .filter(|a| a.is_finite() && a.abs() <= 1.0e6)
        .map_or(90.0, |a| a.rem_euclid(360.0));
    let stops: Vec<Value> = stops
        .iter()
        .map(|(pos, c)| json!({ "color": to_hex(*c), "position": pos }))
        .collect();
    let note = match grad.attr("type") {
        None | Some("lin") => None,
        Some(other) => Some(format!(
            "gradient of type `{}` drawn as a linear gradient",
            clip(other, 32)
        )),
    };
    Some((
        json!({ "type": "linear", "angle": angle, "stops": stops }),
        note,
    ))
}

pub(crate) fn outline(bg: Option<&Item>, palette: &Palette) -> Option<Value> {
    let bg = bg?;
    if bg.child("noLine").is_some() {
        return None;
    }
    let color = match bg.child("solidLine") {
        Some(line) => resolve(line.items(), palette)?,
        // A gradient outline is approximated by its first stop.
        None => bg
            .child("gradLine")?
            .child("stops")
            .and_then(|s| s.children("stop").next())
            .and_then(|s| resolve(s.items(), palette))?,
    };
    let style = bg.child("lineStyle");
    let width = style
        .and_then(|l| num_f32(l, "w"))
        .filter(|w| *w > 0.0)
        .unwrap_or(1.0)
        .clamp(0.25, 50.0);
    let mut line = json!({ "color": to_hex(color), "width": width });
    let dash = match style.and_then(|l| l.attr("dash")) {
        Some("sqDot" | "rndDot") => Some("dot"),
        Some("dash") => Some("dash"),
        _ => None,
    };
    if let Some(dash) = dash {
        line["dash"] = json!(dash);
    }
    // `rnd` joins corners round; `mtr` and `def` keep the default miter.
    if style.and_then(|l| l.attr("join")) == Some("rnd") {
        line["join"] = json!("round");
    }
    Some(line)
}

pub(crate) fn shape_kind(cx: &mut Ctx<'_>, scx: &SlideCx<'_>, el: &Item, shape: &str) -> Value {
    let bg = el.child("bG");
    let picture = bg.and_then(|b| b.child("picFill")).and_then(|p| {
        Some((
            cx.media_for(guid(p, "assetG"), scx.slide_no, "picture fill")?,
            flag(p, "tile") == Some(true),
        ))
    });
    // A shape that sets its line but no fill at all draws as an outline: the
    // published player leaves it unfilled.
    // So does one that only turns its line off (`noLine`): a rectangle holding
    // text with no box drawn.
    let outline_only = picture.is_none()
        && bg.is_some_and(|b| {
            b.child("solidLine").is_some()
                || b.child("gradLine").is_some()
                || b.child("noLine").is_some()
        });
    let fill = match fill(bg, scx.palette) {
        Some(Some(c)) => to_hex(c),
        Some(None) => "#00000000".to_string(),
        None if outline_only => "#00000000".to_string(),
        None => to_hex(scx.palette.accent()),
    };
    let mut m = Map::new();
    m.insert("type".into(), json!("shape"));
    m.insert("shape".into(), json!(shape));
    m.insert("fill".into(), json!(fill));
    if let Some((src, tile)) = picture {
        let mode = if tile { "tile" } else { "stretch" };
        m.insert(
            "fill_style".into(),
            json!({ "type": "picture", "src": src, "mode": mode }),
        );
    } else if let Some((style, note)) = gradient(bg, scx.palette) {
        m.insert("fill_style".into(), style);
        if let Some(note) = note {
            cx.report.note(Some(scx.slide_no), NoteKind::Object, note);
        }
    }
    if let Some(o) = outline(bg, scx.palette) {
        m.insert("outline".into(), o);
    }
    if let Some(t) = rich(scx, el) {
        m.insert("text".into(), shape_text(t, el, placeholder(scx, el)));
    }
    if shape == "rounded_rectangle"
        && let Some(r) = corner_fraction(el)
    {
        m.insert("adjust".into(), json!([r]));
    }
    if let Some(cuts) = snip_cuts(el, shape) {
        m.insert("adjust".into(), json!(cuts));
    }
    if let Some(adjust) = block_arc_adjust(el, shape) {
        m.insert("adjust".into(), json!(adjust));
    }
    if matches!(
        shape,
        "callout_rectangle" | "callout_rounded" | "callout_oval"
    ) && let Some(tail) = callout_tail(el)
    {
        m.insert("adjust".into(), json!(tail));
    }
    Value::Object(m)
}

/// A callout's tail tip from `prstGeom › …Callout › v`, as the model's adjustment
/// pair (fractions of the frame, the tip may lie outside it). Both coordinates
/// must be present and finite.
fn callout_tail(el: &Item) -> Option<Vec<f32>> {
    let v = el
        .child("prstGeom")?
        .elements()
        .find_map(|geom| geom.child("v"))?;
    let (x, y) = (num_f32(v, "x")?, num_f32(v, "y")?);
    if !(x.is_finite() && y.is_finite()) {
        return None;
    }
    Some(vec![x.clamp(-2.0, 3.0), y.clamp(-2.0, 3.0)])
}

/// A block arc's band and sweep from `prstGeom › blockArc`, as the model's
/// adjustments (thickness, start, end): `@radius` is the band's thickness as a
/// fraction of the shorter side, `@angle1` and `@angle2` the start and end in
/// degrees clockwise from the right, the arc swept clockwise from start to end.
/// Unset values keep the drawing's defaults (a 0.25 band over the top half).
fn block_arc_adjust(el: &Item, shape: &str) -> Option<Vec<f32>> {
    if shape != "block_arc" {
        return None;
    }
    let geom = el.child("prstGeom")?.child("blockArc")?;
    let read = |name: &str| num_f32(geom, name).filter(|v| v.is_finite());
    let (thickness, start, end) = (read("radius"), read("angle1"), read("angle2"));
    if thickness.is_none() && start.is_none() && end.is_none() {
        return None;
    }
    let tau = std::f32::consts::TAU;
    let start = start.unwrap_or(180.0).to_radians().rem_euclid(tau);
    let mut end = end.unwrap_or(0.0).to_radians().rem_euclid(tau);
    if end <= start {
        end += tau;
    }
    let raw = [thickness.unwrap_or(0.25), start, end];
    Some(coursecraft_course::clamp_adjust(
        coursecraft_course::ShapeKind::BlockArc,
        &raw,
    ))
}

/// The corner cuts of a snipped rectangle (or the corner radius of a same-side rounded
/// one), from the geometry child of `prstGeom`
/// (same element name as the shape): `@corner` for one corner, `@l` and `@r` for
/// two pairs. Values are fractions of the shorter side, like the model's.
fn snip_cuts(el: &Item, shape: &str) -> Option<Vec<f32>> {
    let geom = el.child("prstGeom")?.child(el.local())?;
    let frac = |name: &str| {
        num_f32(geom, name)
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(0.0, 0.5))
    };
    match shape {
        "snip_single_corner" => Some(vec![frac("corner")?]),
        // Only the top pair is drawn: keep the larger cut.
        "snip_same_side" => {
            let (l, r) = (frac("l").unwrap_or(0.0), frac("r").unwrap_or(0.0));
            Some(vec![l.max(r)])
        }
        // Rounded the same way as the snips: `@r` rounds the top pair and `@l` the
        // bottom pair (`r="0.5" l="0"` is an arch). Only the top pair is drawn.
        "round_same_side" => {
            let (l, r) = (frac("l").unwrap_or(0.0), frac("r").unwrap_or(0.0));
            Some(vec![l.max(r)])
        }
        // `@l` cuts top-left and bottom-right, `@r` top-right and bottom-left.
        "snip_diagonal" => Some(vec![frac("l").unwrap_or(0.0), frac("r").unwrap_or(0.0)]),
        _ => None,
    }
}

/// A shape's text: the element's alignment when the paragraphs set none (drawn
/// shapes and buttons centre by default, a text box drawn as a box does not),
/// vertically centred unless the element says otherwise.
pub(crate) fn shape_text(t: RichText, el: &Item, ph: Option<&Item>) -> Value {
    let mut st = styled(t, el, ph);
    if let Some(Value::Object(style)) = st.get_mut("style") {
        if !is_text_box(el) && !style.contains_key("align") {
            style.insert("align".into(), json!("center"));
        }
        if !style.contains_key("valign") {
            style.insert("valign".into(), json!("middle"));
        }
    }
    Value::Object(st)
}

/// Rounded corners (`rndC`) as the model's corner adjustment: a fraction of the
/// shorter side, `0.5` fully round. Corners given in pixels (`usePc="false"`) are
/// divided by the shorter side; the largest corner is kept.
fn corner_fraction(el: &Item) -> Option<f32> {
    let c = el.first::<RndC>()?;
    let r = [&c.r_tl, &c.r_tr, &c.r_bl, &c.r_br]
        .into_iter()
        .filter_map(n_f32)
        .filter(|v| v.is_finite() && *v >= 0.0)
        .fold(None, |acc: Option<f32>, v| {
            Some(acc.map_or(v, |a| a.max(v)))
        })?;
    let fraction = if super::values::f(&c.use_pc) == Some(false) {
        let (l, t, r, b) = ltrb(el);
        let short = (r - l).abs().min((b - t).abs());
        if short < 1.0 {
            return None;
        }
        r / short
    } else {
        r
    };
    Some(fraction.clamp(0.0, 0.5))
}

fn line_kind(scx: &SlideCx<'_>, el: &Item) -> Value {
    let (l, t, r, b) = ltrb(el);
    let (w, h) = ((r - l).abs(), (b - t).abs());
    // From the `loc`'s first corner to its second; a `loc` with swapped sides
    // flips the object (see `finish`), which turns the line round.
    let (from, to) = if h < 2.0 {
        ((0.0, 0.5), (1.0, 0.5))
    } else if w < 2.0 {
        ((0.5, 0.0), (0.5, 1.0))
    } else {
        ((0.0, 0.0), (1.0, 1.0))
    };
    let bg = el.child("bG");
    let outline = outline(bg, scx.palette)
        .unwrap_or_else(|| json!({ "color": to_hex(scx.palette.text()), "width": 1.0 }));
    let mut m = Map::new();
    m.insert("type".into(), json!("path"));
    m.insert(
        "points".into(),
        json!([{ "x": from.0, "y": from.1 }, { "x": to.0, "y": to.1 }]),
    );
    m.insert("outline".into(), outline);
    let heads = bg
        .and_then(|b| b.child("lineStyle"))
        .and_then(|s| s.child("arrow"));
    for (tag, key) in [("begin", "start_end"), ("end", "end_end")] {
        if let Some(end) = heads
            .and_then(|a| a.child(tag))
            .and_then(|e| line_end(e.attr("type")))
        {
            m.insert(key.into(), json!(end));
        }
    }
    Value::Object(m)
}

/// The half-angle of a speech bubble's pointer where it leaves the ellipse,
/// measured on the ellipse as a circle (about 11°).
const CALLOUT_WEDGE_HALF_ANGLE: f32 = 0.19;

/// A legacy oval callout (`origOvalCallout`, `prstGeom › legacyOvalCallout › v`)
/// as a closed path: the ellipse fills the `loc`, and the pointer runs to `v`, a
/// fraction of the `loc` that may lie outside it. The model's oval callout keeps
/// its bubble in the top of the frame with the pointer below, so it cannot point
/// anywhere else. The frame grows to hold the pointer, and moves so the object
/// still turns about the `loc`'s centre as Storyline turns it. `None` when the
/// pointer is missing or not finite.
fn oval_callout(scx: &SlideCx<'_>, el: &Item) -> Option<(Value, Value)> {
    let v = el
        .child("prstGeom")?
        .child("legacyOvalCallout")?
        .child("v")?;
    let (vx, vy) = (num_f32(v, "x")?, num_f32(v, "y")?);
    if !(vx.is_finite() && vy.is_finite()) {
        return None;
    }
    let (vx, vy) = (vx.clamp(-4.0, 5.0), vy.clamp(-4.0, 5.0));
    let (l, t, r, b) = ltrb(el);
    let (w, h) = (
        (r - l).abs().clamp(1.0, MAX_OBJECT_FRAME_SIZE),
        (b - t).abs().clamp(1.0, MAX_OBJECT_FRAME_SIZE),
    );
    // On the unit circle: the pointer's direction, and whether it leaves the ellipse.
    let (nx, ny) = ((vx - 0.5) * 2.0, (vy - 0.5) * 2.0);
    let outside = nx.hypot(ny) > 1.0;
    let theta = ny.atan2(nx);
    let on_ellipse = |a: f32| (0.5 + 0.5 * a.cos(), 0.5 + 0.5 * a.sin());
    const STEPS: usize = 72;
    let mut pts: Vec<(f32, f32)> = Vec::with_capacity(STEPS + 2);
    if outside {
        let start = theta + CALLOUT_WEDGE_HALF_ANGLE;
        let sweep = std::f32::consts::TAU - 2.0 * CALLOUT_WEDGE_HALF_ANGLE;
        for i in 0..=STEPS {
            pts.push(on_ellipse(start + sweep * i as f32 / STEPS as f32));
        }
        pts.push((vx, vy));
    } else {
        for i in 0..STEPS {
            pts.push(on_ellipse(std::f32::consts::TAU * i as f32 / STEPS as f32));
        }
    }
    // The frame around ellipse and pointer, in `loc` fractions.
    let (x0, y0) = (vx.min(0.0), vy.min(0.0));
    let (x1, y1) = (vx.max(1.0), vy.max(1.0));
    let (fw, fh) = (x1 - x0, y1 - y0);
    let round = |v: f32| (v * 10_000.0).round() / 10_000.0;
    let points: Vec<Value> = pts
        .iter()
        .map(|(x, y)| json!({ "x": round(((x - x0) / fw).clamp(0.0, 1.0)), "y": round(((y - y0) / fh).clamp(0.0, 1.0)) }))
        .collect();
    let bg = el.child("bG");
    let mut m = Map::new();
    m.insert("type".into(), json!("path"));
    m.insert("points".into(), Value::Array(points));
    m.insert("closed".into(), json!(true));
    let fill = match fill(bg, scx.palette) {
        Some(Some(c)) => to_hex(c),
        Some(None) => "#00000000".to_string(),
        None => to_hex(scx.palette.accent()),
    };
    m.insert("fill".into(), json!(fill));
    let outline =
        outline(bg, scx.palette).unwrap_or_else(|| json!({ "color": "#00000000", "width": 0.0 }));
    m.insert("outline".into(), outline);
    // The frame in slide pixels, its centre moved so a turn about it matches a
    // turn of the whole about the `loc`'s centre.
    let (pw, ph) = (
        (fw * w).clamp(1.0, MAX_OBJECT_FRAME_SIZE),
        (fh * h).clamp(1.0, MAX_OBJECT_FRAME_SIZE),
    );
    let loc_centre = (l.min(r) + w * 0.5, t.min(b) + h * 0.5);
    let offset = (((x0 + x1) * 0.5 - 0.5) * w, ((y0 + y1) * 0.5 - 0.5) * h);
    let rot = num_f32(el, "rot")
        .filter(|r| r.is_finite() && *r > 0.0 && *r < 360.0)
        .unwrap_or(0.0)
        .to_radians();
    let turned = (
        offset.0 * rot.cos() - offset.1 * rot.sin(),
        offset.0 * rot.sin() + offset.1 * rot.cos(),
    );
    let round2 = |v: f32| f64::from((v * 100.0).round() / 100.0);
    let frame = json!({
        "x": round2(loc_centre.0 + turned.0 - pw * 0.5),
        "y": round2(loc_centre.1 + turned.1 - ph * 0.5),
        "w": round2(pw),
        "h": round2(ph),
    });
    Some((Value::Object(m), frame))
}

/// A line end's `@type` as a path line end, or `None` when there is none.
fn line_end(kind: Option<&str>) -> Option<&'static str> {
    match kind? {
        "triangle" | "stealth" => Some("arrow"),
        "arrow" | "open" => Some("open_arrow"),
        "diamond" => Some("diamond"),
        "oval" => Some("dot"),
        _ => None,
    }
}

/// A picture whose state copy shows another picture (a hover in another colour,
/// a greyed visited icon) swaps its `src` in that state.
fn state_pictures(
    cx: &mut Ctx<'_>,
    scx: &SlideCx<'_>,
    el: &Item,
    obj: &Map<String, Value>,
    states: &mut [Value],
) {
    let Some(base_src) = obj
        .get("kind")
        .filter(|k| k.get("type").and_then(Value::as_str) == Some("image"))
        .and_then(|k| k.get("src"))
        .and_then(Value::as_str)
        .map(str::to_string)
    else {
        return;
    };
    let Some(list) = el.child("stateLst") else {
        return;
    };
    let base_asset = guid(el, "assetG");
    for def in states.iter_mut() {
        let Some(name) = def.get("name").and_then(Value::as_str).map(str::to_string) else {
            continue;
        };
        let Some(copy) = list
            .elements()
            .take(32)
            .find(|s| state_name(s.attr("name").unwrap_or_default()) == name)
            .and_then(|s| s.child("shapeLst"))
            .and_then(|l| l.elements().next())
            .filter(|c| matches!(c.local(), "pic" | "svgimage" | "char"))
        else {
            continue;
        };
        let asset = guid(copy, "assetG");
        if asset.is_none() || asset == base_asset {
            continue;
        }
        if let Some(src) = cx.media_for(asset, scx.slide_no, "picture")
            && src != base_src
            && let Value::Object(m) = def
        {
            m.insert("src".into(), json!(src));
        }
    }
}

fn image_kind(cx: &mut Ctx<'_>, scx: &SlideCx<'_>, el: &Item) -> Option<Value> {
    let src = cx.media_for(guid(el, "assetG"), scx.slide_no, "picture")?;
    let alt = el
        .child_text("alt")
        .map(|a| a.trim().to_string())
        .filter(|a| !looks_like_path(a))
        .map(|a| clip(&a, 2_000))
        .unwrap_or_default();
    let mut kind = json!({ "type": "image", "src": src, "alt": alt });
    if let (Some(c), _, _) = crop(el, cx.picture_size(&src))
        && let Value::Object(m) = &mut kind
    {
        m.insert("crop".into(), c);
    }
    Some(kind)
}

/// How far (px) a crop rectangle may pass the stored picture and still be read against it.
const CROP_TOLERANCE: f64 = 1.5;

/// A picture's `crop` against the stored file's pixel `size`: the crop as fractions of
/// the picture, and whether a negative `@scaleX` / `@scaleY` mirrors it. The rectangle
/// (`rect@l,t,r,b`) is in the original picture's pixels; when it does not fit the stored
/// file, or keeps all of it, the file is already the part that shows and there is no crop.
pub(crate) fn crop(el: &Item, size: Option<(u32, u32)>) -> (Option<Value>, bool, bool) {
    let Some(c) = el.child("crop") else {
        return (None, false, false);
    };
    let flip_h = num(c, "scaleX").is_some_and(|s| s < 0.0);
    let flip_v = num(c, "scaleY").is_some_and(|s| s < 0.0);
    let window = c.child("rect").and_then(|r| {
        let side = |name: &str| num(r, name).filter(|v| v.is_finite() && *v >= 0.0);
        let (l, t, r, b) = (side("l")?, side("t")?, side("r")?, side("b")?);
        let (w, h) = size?;
        let (w, h) = (f64::from(w), f64::from(h));
        let fits = r > l && b > t && r <= w + CROP_TOLERANCE && b <= h + CROP_TOLERANCE;
        let smaller = r - l < w - CROP_TOLERANCE || b - t < h - CROP_TOLERANCE;
        if !fits || !smaller {
            return None;
        }
        let round = |v: f64| (v * 10_000.0).round() / 10_000.0;
        let x = round((l / w).clamp(0.0, 1.0));
        let y = round((t / h).clamp(0.0, 1.0));
        let cw = round((r - l) / w).min(1.0 - x);
        let ch = round((b - t) / h).min(1.0 - y);
        (cw >= 0.001 && ch >= 0.001).then(|| json!({ "x": x, "y": y, "w": cw, "h": ch }))
    });
    (window, flip_h, flip_v)
}

/// Alt text that is only the file path the picture came from. Importers fill it in
/// from the source file, and a path names a machine and its user, so it is dropped.
fn looks_like_path(alt: &str) -> bool {
    let mut chars = alt.chars();
    let drive = matches!(
        (chars.next(), chars.next(), chars.next()),
        (Some(d), Some(':'), Some('\\' | '/')) if d.is_ascii_alphabetic()
    );
    drive || alt.starts_with(['/', '\\', '~']) || alt.starts_with("file:")
}

fn media_kind(cx: &mut Ctx<'_>, scx: &SlideCx<'_>, el: &Item, kind: &str) -> Option<Value> {
    let src = cx.media_for(guid(el, "assetG"), scx.slide_no, kind)?;
    let mut m = Map::new();
    m.insert("type".into(), json!(kind));
    m.insert("src".into(), json!(src));
    // `advMode="user"` starts the media only from a trigger; any other value plays
    // it when its timeline start is reached.
    let props = el.child("sndProps");
    // The caption file: the sound's, else the video's, else the text-to-speech voice's.
    let captions = props
        .and_then(|p| guid(p, "ccG"))
        .or_else(|| el.child("vidProps").and_then(|p| guid(p, "ccG")))
        .or_else(|| el.child("ttsPrps").and_then(|p| guid(p, "daccG")));
    if let Some(g) = captions
        && let Some(path) = cx.media_for(Some(g), scx.slide_no, "captions")
    {
        if path.ends_with(".vtt") {
            m.insert("captions".into(), json!(path));
        } else {
            cx.report.note(
                Some(scx.slide_no),
                NoteKind::Media,
                "captions entry is not a caption file".to_string(),
            );
        }
    }
    let on_trigger = props.and_then(|p| p.attr("advMode")) == Some("user");
    m.insert("autoplay".into(), json!(!on_trigger));
    if let Some(props) = props
        && let Some(v) = num(props, "volume")
    {
        let v = (v / 100.0).clamp(0.0, 1.0);
        if v < 1.0 {
            m.insert("volume".into(), json!(v));
        }
    }
    Some(Value::Object(m))
}

fn variable_or_note(
    cx: &mut Ctx<'_>,
    scx: &SlideCx<'_>,
    g: Option<&str>,
    what: &str,
) -> Option<String> {
    let name = g.and_then(|g| cx.variable_name(g));
    if name.is_none() {
        cx.report.note(
            Some(scx.slide_no),
            NoteKind::Object,
            format!("{what} without a variable"),
        );
    }
    name
}

fn text_entry_kind(cx: &mut Ctx<'_>, scx: &SlideCx<'_>, el: &Item) -> Option<Value> {
    let variable = variable_or_note(
        cx,
        scx,
        guid(el, "createVarG").or(guid(el, "varG")),
        "text entry",
    )?;
    let placeholder = el
        .child_text("plain")
        .map(|p| clip(p.trim(), 500))
        .unwrap_or_default();
    let mut m = Map::new();
    m.insert("type".into(), json!("text_entry"));
    m.insert("variable".into(), json!(variable));
    if !placeholder.is_empty() {
        m.insert("placeholder".into(), json!(placeholder));
    }
    if flag(el, "multi") == Some(true) {
        m.insert("multiline".into(), json!(true));
    }
    if let Some(n) = el.attr_u32("maxLength").filter(|n| *n > 0) {
        m.insert("max_chars".into(), json!(n.min(100_000)));
    }
    Some(Value::Object(m))
}

fn range(lo: Option<f64>, hi: Option<f64>, default_hi: f64) -> (f64, f64) {
    let lo = lo.unwrap_or(0.0).clamp(-1.0e9, 1.0e9);
    let hi = hi.unwrap_or(default_hi).clamp(-1.0e9, 1.0e9);
    if hi > lo { (lo, hi) } else { (lo, lo + 1.0) }
}

fn slider_kind(cx: &mut Ctx<'_>, scx: &SlideCx<'_>, el: &Item) -> Option<Value> {
    let variable = variable_or_note(cx, scx, guid(el, "varG"), "slider")?;
    let track = el.child("track");
    let (min, max) = range(
        track.and_then(|t| num(t, "start")),
        track.and_then(|t| num(t, "end")),
        10.0,
    );
    Some(json!({ "type": "slider", "variable": variable, "min": min, "max": max, "step": 1.0 }))
}

fn dial_kind(cx: &mut Ctx<'_>, scx: &SlideCx<'_>, el: &Item) -> Option<Value> {
    let data = el.child("dialData");
    let variable = variable_or_note(cx, scx, data.and_then(|d| guid(d, "varG")), "dial")?;
    let values = data.and_then(|d| d.child("values"));
    let (min, max) = range(
        values.and_then(|v| num(v, "start")),
        values.and_then(|v| num(v, "end")),
        10.0,
    );
    let step = data
        .and_then(|d| num(d, "increment"))
        .unwrap_or(1.0)
        .clamp(0.0, max - min);
    Some(json!({ "type": "dial", "variable": variable, "min": min, "max": max, "step": step }))
}

/// Most points in one path outline (the model's limit).
const MAX_PATH_POINTS: usize = 2_000;

/// Most extra outlines (subpaths) kept from one vector graphic.
const MAX_SUBPATHS: usize = 200;

/// Samples per cubic segment used only to measure a curve's bounds.
const BOUNDS_STEPS: usize = 16;

/// One figure of a vector graphic as a Bézier chain: the start point, then each
/// segment's two controls and its end. A line repeats its ends as controls.
struct Figure {
    chain: Vec<(f32, f32)>,
    closed: bool,
}

/// A vector graphic stored as a GDI+-style path: `points/point@x,y` and a base64
/// `types` byte per point (0 starts a figure, 1 line, 3 Bézier, flag 0x80 closes it).
/// It becomes a `bezier` path, so the curves stay curves and are drawn at any size:
/// the first figure is the outline and the rest its `subpaths`, filled with the
/// even-odd rule so holes stay open. The curves' bounds are fitted to the frame.
pub(crate) fn vector_kind(scx: &SlideCx<'_>, el: &Item) -> Option<Value> {
    if el.child("points").is_none() {
        return polyline_kind(scx, el);
    }
    let pts: Vec<(f32, f32)> = el
        .child("points")?
        .children("point")
        .take(20_000)
        .filter_map(|p| Some((num_f32(p, "x")?, num_f32(p, "y")?)))
        .collect();
    let types = decode_base64(el.child_text("types")?.trim())?;
    let mut figures: Vec<Figure> = figures(&pts, &types)
        .into_iter()
        .filter(|f| f.chain.len() >= 4)
        .take(MAX_SUBPATHS.saturating_add(1))
        .collect();
    for f in &mut figures {
        fit_points(f);
    }
    let (x0, y0, x1, y1) = chain_bounds(&figures)?;
    let (w, h) = ((x1 - x0).max(1e-3), (y1 - y0).max(1e-3));
    let fit = |f: &Figure| -> Vec<Value> {
        f.chain
            .iter()
            .map(|(x, y)| json!({ "x": ((x - x0) / w).clamp(0.0, 1.0), "y": ((y - y0) / h).clamp(0.0, 1.0) }))
            .collect()
    };
    let mut iter = figures.iter();
    let first = iter.next()?;
    let subpaths: Vec<Value> = iter
        .map(|f| json!({ "points": fit(f), "closed": f.closed }))
        .collect();
    let bg = el.child("bG");
    let fill = match fill(bg, scx.palette) {
        Some(Some(c)) => Some(to_hex(c)),
        Some(None) => None,
        None => Some(to_hex(scx.palette.text())),
    };
    let closed = first.closed || fill.is_some();
    let mut m = Map::new();
    m.insert("type".into(), json!("path"));
    m.insert("style".into(), json!("bezier"));
    m.insert("points".into(), Value::Array(fit(first)));
    if closed {
        m.insert("closed".into(), json!(true));
        if let Some(f) = fill {
            m.insert("fill".into(), json!(f));
        }
    }
    if !subpaths.is_empty() {
        m.insert("subpaths".into(), Value::Array(subpaths));
    }
    let outline =
        outline(bg, scx.palette).unwrap_or_else(|| json!({ "color": "#00000000", "width": 0.0 }));
    m.insert("outline".into(), outline);
    Some(Value::Object(m))
}

/// Thin a polyline over the model's point limit down to that limit, evenly
/// spaced (as [`fit_points`] thins a vector figure) and keeping both ends, so
/// the shape is kept rather than dropped when the course is validated.
fn thin_polyline(points: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let n = points.len();
    if n <= MAX_PATH_POINTS || n < 2 {
        return points.to_vec();
    }
    let last = n.saturating_sub(1);
    let span = MAX_PATH_POINTS.saturating_sub(1);
    (0..MAX_PATH_POINTS)
        .filter_map(|i| {
            let at = (i.saturating_mul(last).saturating_add(span / 2)) / span;
            points.get(at).copied()
        })
        .collect()
}

/// A freeform drawn as straight segments (`pts/pt`, each point a `0..=1` fraction
/// of the object's frame), such as a feedback layout's check mark. Open unless it
/// has a fill; the line style gives the outline.
fn polyline_kind(scx: &SlideCx<'_>, el: &Item) -> Option<Value> {
    let raw: Vec<(f32, f32)> = el
        .child("pts")?
        .children("pt")
        .take(20_000)
        .filter_map(|p| Some((num_f32(p, "x")?, num_f32(p, "y")?)))
        .filter(|(x, y)| x.is_finite() && y.is_finite())
        .map(|(x, y)| (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)))
        .collect();
    let points: Vec<Value> = thin_polyline(&raw)
        .into_iter()
        .map(|(x, y)| json!({ "x": x, "y": y }))
        .collect();
    if points.len() < 2 {
        return None;
    }
    let bg = el.child("bG");
    let fill = match fill(bg, scx.palette) {
        Some(Some(c)) => Some(to_hex(c)),
        _ => None,
    };
    let mut m = Map::new();
    m.insert("type".into(), json!("path"));
    m.insert("points".into(), Value::Array(points));
    if let Some(f) = fill {
        m.insert("closed".into(), json!(true));
        m.insert("fill".into(), json!(f));
    }
    let outline =
        outline(bg, scx.palette).unwrap_or_else(|| json!({ "color": "#00000000", "width": 0.0 }));
    m.insert("outline".into(), outline);
    Some(Value::Object(m))
}

/// Split GDI+ path points into Bézier-chain figures. A malformed curve (fewer than
/// three points left) ends the figure with a line to its first point.
fn figures(pts: &[(f32, f32)], types: &[u8]) -> Vec<Figure> {
    let mut out: Vec<Figure> = Vec::new();
    let mut cur: Vec<(f32, f32)> = Vec::new();
    let mut i = 0usize;
    while let Some(&p) = pts.get(i) {
        let t = types.get(i).copied().unwrap_or(1);
        let mut last_flag = t;
        if t & 0x07 == 0 || cur.is_empty() {
            if cur.len() >= 4 {
                out.push(Figure {
                    chain: std::mem::take(&mut cur),
                    closed: false,
                });
            }
            cur.clear();
            cur.push(p);
            i = i.saturating_add(1);
        } else if let (3, Some(&c2), Some(&end)) = (
            t & 0x07,
            pts.get(i.saturating_add(1)),
            pts.get(i.saturating_add(2)),
        ) {
            cur.extend([p, c2, end]);
            last_flag = types.get(i.saturating_add(2)).copied().unwrap_or(t);
            i = i.saturating_add(3);
        } else {
            let from = cur.last().copied().unwrap_or(p);
            cur.extend([from, p, p]);
            i = i.saturating_add(1);
        }
        if last_flag & 0x80 != 0 && cur.len() >= 4 {
            out.push(Figure {
                chain: std::mem::take(&mut cur),
                closed: true,
            });
        }
    }
    if cur.len() >= 4 {
        out.push(Figure {
            chain: cur,
            closed: false,
        });
    }
    out
}

/// Keep a figure within the model's point limit. A longer one is sampled down to
/// straight segments, which keeps its shape roughly.
fn fit_points(f: &mut Figure) {
    if f.chain.len() <= MAX_PATH_POINTS {
        return;
    }
    let ends: Vec<(f32, f32)> = f.chain.iter().copied().step_by(3).collect();
    let step = ends.len().div_ceil(MAX_PATH_POINTS / 3).max(1);
    let mut kept: Vec<(f32, f32)> = ends.iter().copied().step_by(step).collect();
    // Sampling can miss the figure's last end; keep it, as both ends are the shape.
    if let Some(&last) = ends.last()
        && kept.last() != Some(&last)
    {
        kept.push(last);
    }
    let mut chain = Vec::with_capacity(kept.len().saturating_mul(3));
    for (i, p) in kept.iter().enumerate() {
        match chain.last().copied() {
            Some(from) if i > 0 => chain.extend([from, *p, *p]),
            _ => chain.push(*p),
        }
    }
    f.chain = chain;
}

/// The bounds of the drawn curves (not of their control points).
fn chain_bounds(figures: &[Figure]) -> Option<(f32, f32, f32, f32)> {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let mut grow = |(x, y): (f32, f32)| {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    };
    for f in figures {
        let Some(&start) = f.chain.first() else {
            continue;
        };
        grow(start);
        let mut from = start;
        for &[c1, c2, end] in f.chain.get(1..).unwrap_or_default().as_chunks::<3>().0 {
            for s in 1..=BOUNDS_STEPS {
                grow(cubic(from, c1, c2, end, s as f32 / BOUNDS_STEPS as f32));
            }
            from = end;
        }
    }
    (x0 <= x1 && y0 <= y1).then_some((x0, y0, x1, y1))
}

fn cubic(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), p3: (f32, f32), t: f32) -> (f32, f32) {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    (
        a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0,
        a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1,
    )
}

/// Standard base64 (RFC 4648), padding optional; `None` on any other character.
fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len().saturating_mul(3) / 4);
    let mut acc = 0u32;
    let mut bits = 0u32;
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}

/// By paragraph: each paragraph keeps its own start, relative to the object's (which
/// is the first paragraph's). Paragraphs never moved apart all share one start and play
/// one after another over the entrance, as even spacing does.
fn play_by_paragraph(obj: &mut Map<String, Value>, el: &Item, by_paragraph: bool) {
    let Some(Value::Object(entrance)) = obj.get_mut("entrance").filter(|_| by_paragraph) else {
        return;
    };
    entrance.insert("sequence".into(), json!("by_paragraph"));
    let starts = crate::import::timeline::paragraph_starts(el);
    let moved_apart = starts.windows(2).any(|w| w[0] != w[1]);
    if moved_apart && let Some(&first) = starts.iter().min() {
        let offsets: Vec<u32> = starts.iter().map(|s| s.saturating_sub(first)).collect();
        entrance.insert("paragraph_starts_ms".into(), json!(offsets));
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{draw_order, frame, looks_like_path, no_wrap, text_insets};
    use crate::model::parse_document as parse;

    #[test]
    fn unknown_shapes_are_read_by_name_and_mirrored_text_keeps_its_margins() {
        // A snipped rectangle the typed model does not know, drawn mirrored: its
        // `loc` sides are swapped and its text bounds measured from the far side.
        let el = parse(
            br#"<snipSingleCorner wrap="none"><loc l="1921" t="985" r="1657" b="1080" /><bounds l="-229" t="10" r="-10" b="85" /></snipSingleCorner>"#,
        )
        .unwrap();
        let f = frame(&el);
        assert_eq!(
            (f["x"].as_f64(), f["w"].as_f64()),
            (Some(1657.0), Some(264.0))
        );
        let ins = text_insets(&el).unwrap();
        assert_eq!(ins["left"], 35.0);
        assert_eq!(ins["right"], 10.0);
        assert!(!no_wrap(&el, None), "shapes always wrap");
    }

    #[test]
    fn text_bounds_left_from_a_smaller_size_take_their_far_sides_from_the_margins() {
        // Widened from 300 to 500 px: `bounds` still ends 30 px before the old
        // right edge, the margins give the new one. An oval's own text area
        // insets both sides and is kept.
        let stale = parse(
            br#"<roundRect><loc l="90" t="460" r="590" b="560" /><textMargin l="30" t="-1" r="30" b="-1" /><bounds l="30" t="5" r="270" b="95" /><margins l="0" t="0" r="0" b="0" /></roundRect>"#,
        )
        .unwrap();
        let ins = text_insets(&stale).unwrap();
        assert_eq!(
            (ins["left"].as_f64(), ins["right"].as_f64()),
            (Some(30.0), Some(30.0))
        );
        assert_eq!(
            (ins["top"].as_f64(), ins["bottom"].as_f64()),
            (Some(5.0), Some(5.0))
        );
        let oval = parse(
            br#"<oval><loc l="0" t="0" r="200" b="200" /><textMargin l="10" t="5" r="10" b="5" /><bounds l="39" t="34" r="161" b="166" /></oval>"#,
        )
        .unwrap();
        assert_eq!(text_insets(&oval).unwrap()["right"].as_f64(), Some(39.0));
    }

    #[test]
    fn text_boxes_stay_on_one_line_as_the_player_draws_them() {
        let box_with = |attrs: &str| parse(format!("<textBox {attrs} />").as_bytes()).unwrap();
        assert!(no_wrap(&box_with(r#"wrap="false" autoFit="resize""#), None));
        assert!(no_wrap(&box_with(r#"wrap="none" autoFit="def""#), None));
        assert!(!no_wrap(&box_with(r#"wrap="none" autoFit="resize""#), None));
        assert!(!no_wrap(&box_with(r#"wrap="true""#), None));
        // `def` takes the layout placeholder's: a body placeholder set to resize wraps.
        let resize = box_with(r#"wrap="none" autoFit="resize""#);
        let fixed = box_with(r#"wrap="none" autoFit="def""#);
        assert!(!no_wrap(
            &box_with(r#"wrap="none" autoFit="def""#),
            Some(&resize)
        ));
        assert!(no_wrap(
            &box_with(r#"wrap="none" autoFit="def""#),
            Some(&fixed)
        ));
        assert!(no_wrap(
            &box_with(r#"wrap="none" autoFit="none""#),
            Some(&resize)
        ));
    }

    #[test]
    fn group_members_draw_in_tree_order_by_z() {
        // A group holding a card (z 0) and a nested group (z 1) whose members are
        // stored before the card.
        let list = parse(
            br#"<shapeLst>
  <textBox g="t" zOrder="0" />
  <oval g="dot" parentG="inner" zOrder="0" />
  <pic g="icon" parentG="inner" zOrder="1" />
  <roundRect g="card" parentG="outer" zOrder="0" />
  <group g="inner" parentG="outer" zOrder="1" />
  <group g="outer" zOrder="2" />
  <textBox g="late" zOrder="1" />
  <oval g="orphan" parentG="missing" />
</shapeLst>"#,
        )
        .unwrap();
        let stored: Vec<_> = list.elements().collect();
        let order: Vec<&str> = draw_order(&stored)
            .iter()
            .map(|e| e.attr("g").unwrap())
            .collect();
        assert_eq!(
            order,
            [
                "t", "late", "outer", "card", "inner", "dot", "icon", "orphan"
            ]
        );
    }

    #[test]
    fn file_paths_are_not_alt_text() {
        for path in [
            "/home/someone/logo.png",
            "C:\\Users\\someone\\pic.jpg",
            "\\\\server\\share\\a.png",
            "file:///tmp/a.png",
            "~/a.png",
        ] {
            assert!(looks_like_path(path), "{path}");
        }
        for alt in ["A dot", "Logo of the company", "3:4 ratio chart", "and/or"] {
            assert!(!looks_like_path(alt), "{alt}");
        }
    }
}
