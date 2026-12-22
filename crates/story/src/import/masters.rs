//! Masters and layouts (catalog page `masters.md`): each master's colours, fonts and
//! background, found from a slide's layout GUID, and the objects and triggers a master and
//! its layout draw and run on every slide made from the layout.

use std::collections::{HashMap, HashSet};

use craft_opc::Package;
use serde_json::{Map, Value, json};

use super::colors::{Palette, resolve, to_hex};
use super::context::{Ctx, soft_part};
use super::objects::{self, PendingTrigger, SlideCx};
use super::text::Fonts;
use super::timeline;
use super::triggers::{self, SlideInfo};
use super::values::g;
use crate::NoteKind;
use crate::model::{Bg, Element, Item, Layout, SolidFill};

/// Masters' colours, fonts and backgrounds, found from each layout's GUID.
pub(crate) struct Masters {
    list: Vec<(Palette, Fonts, Background)>,
    /// Layout GUID → (master index, the layout's own background, layout index).
    by_layout: HashMap<String, (usize, Background, usize)>,
    fallback: (Palette, Fonts, Background),
    /// The masters' and layouts' parts, for their own objects.
    master_parts: Vec<Item>,
    layout_parts: Vec<Item>,
}

/// A slide's, layout's or master's background: its colour and, for a gradient, the
/// `background_fill` drawn over it (the colour is then the gradient's first stop).
#[derive(Clone, Default)]
pub(crate) struct Background {
    pub(crate) color: Option<String>,
    pub(crate) fill: Option<Value>,
}

impl Background {
    /// A part's background (`bg › solidFill` or `bg › gradFill`), with a note to
    /// report when the gradient is drawn other than as written.
    pub(crate) fn of(root: &Item, palette: &Palette) -> (Self, Option<String>) {
        if let Some((fill, note)) = objects::gradient(root.child("bg"), palette) {
            let color = objects::fill(root.child("bg"), palette)
                .flatten()
                .map(to_hex);
            return (
                Self {
                    color,
                    fill: Some(fill),
                },
                note,
            );
        }
        let color = root
            .first::<Bg>()
            .and_then(|b| b.first::<SolidFill>())
            .and_then(|f| resolve(&f.children, palette))
            .map(to_hex);
        (Self { color, fill: None }, None)
    }

    fn is_empty(&self) -> bool {
        self.color.is_none() && self.fill.is_none()
    }

    /// Put the colour and fill on a slide or master object.
    pub(crate) fn apply(&self, s: &mut Map<String, Value>) {
        if let Some(c) = &self.color {
            s.insert("background".into(), json!(c));
        }
        if let Some(f) = &self.fill {
            s.insert("background_fill".into(), f.clone());
        }
    }
}

/// Give a slide the background its layout or master paints when it has none of its own.
pub(crate) fn with_background(mut slide: Value, background: &Background) -> Value {
    if let Some(s) = slide.as_object_mut()
        && !s.contains_key("background")
        && !s.contains_key("background_fill")
    {
        background.apply(s);
    }
    slide
}

impl Masters {
    pub(crate) fn read(pkg: &Package, story_part: &str, report: &mut crate::ImportReport) -> Self {
        let mut list = Vec::new();
        let mut by_layout = HashMap::new();
        let mut master_parts = Vec::new();
        let mut layout_parts = Vec::new();
        let theme = pkg
            .rels(story_part)
            .list
            .into_iter()
            .find(|r| r.kind() == "theme");
        if let Some(theme) = theme {
            if soft_part(pkg, &theme.target).is_none() {
                report.note(
                    None,
                    NoteKind::Object,
                    "the theme part could not be read, so the masters' theme colours and fonts were left out",
                );
            }
            for rel in pkg
                .rels(&theme.target)
                .list
                .iter()
                .filter(|r| r.kind() == "slideMaster")
                .take(200)
            {
                let Some(master) = soft_part(pkg, &rel.target) else {
                    report.note(
                        None,
                        NoteKind::Object,
                        "a slide master could not be read, so its objects, theme colours and fonts were left out",
                    );
                    continue;
                };
                let palette = Palette::from_master(&master);
                let (bg, _) = Background::of(&master, &palette);
                let fonts = Fonts::from_master(&master, &palette);
                list.push((palette, fonts, bg));
                master_parts.push(master);
                let idx = list.len().saturating_sub(1);
                for lrel in pkg
                    .rels(&rel.target)
                    .list
                    .iter()
                    .filter(|r| r.kind() == "slideLayout")
                    .take(500)
                {
                    if let Some(layout) = soft_part(pkg, &lrel.target) {
                        let bg = list
                            .get(idx)
                            .map(|m| Background::of(&layout, &m.0).0)
                            .unwrap_or_default();
                        let li = layout_parts.len();
                        // Slides name their layout by its `internalG`, or by `g`
                        // where the layout carries no `internalG`.
                        let keys = layout
                            .get::<Layout>()
                            .map(|l| [g(&l.internal_g), g(&l.g)])
                            .unwrap_or_default();
                        for key in keys.into_iter().flatten() {
                            by_layout
                                .entry(key.to_string())
                                .or_insert((idx, bg.clone(), li));
                        }
                        layout_parts.push(layout);
                    } else {
                        report.note(
                            None,
                            NoteKind::Object,
                            "a slide layout could not be read, so its objects were left out",
                        );
                    }
                }
            }
        }
        let fallback = list.first().cloned().unwrap_or_default();
        Self {
            list,
            by_layout,
            fallback,
            master_parts,
            layout_parts,
        }
    }

    /// Index of the master `layout` belongs to, for counting which master the
    /// slides use most.
    pub(crate) fn master_of(&self, layout: Option<&str>) -> Option<usize> {
        layout
            .and_then(|g| self.by_layout.get(g))
            .map(|(i, _, _)| *i)
    }

    /// The palette and fonts of master `index`.
    pub(crate) fn master(&self, index: usize) -> Option<(&Palette, &Fonts)> {
        self.list.get(index).map(|(p, f, _)| (p, f))
    }

    /// The palette, fonts and inherited background (the layout's, else the
    /// master's) for a slide on `layout`.
    pub(crate) fn for_layout(&self, layout: Option<&str>) -> (&Palette, &Fonts, &Background) {
        let found = layout.and_then(|g| self.by_layout.get(g));
        let entry = found
            .and_then(|(i, _, _)| self.list.get(*i))
            .unwrap_or(&self.fallback);
        let bg = found
            .map(|(_, bg, _)| bg)
            .filter(|bg| !bg.is_empty())
            .unwrap_or(&entry.2);
        (&entry.0, &entry.1, bg)
    }

    /// The layout index and the master and layout parts for a slide on `layout`.
    pub(crate) fn parts(&self, layout: Option<&str>) -> Option<(usize, &Item, &Item)> {
        let (mi, _, li) = layout.and_then(|g| self.by_layout.get(g))?;
        Some((
            *li,
            self.master_parts.get(*mi)?,
            self.layout_parts.get(*li)?,
        ))
    }
}

/// What a Story master and one of its layouts draw and do on every slide made from
/// that layout.
#[derive(Default)]
pub(crate) struct MasterParts {
    /// The CourseCraft master: the objects, groups and triggers that are the same on
    /// every slide. `None` when nothing is.
    pub(crate) master: Option<Value>,
    /// Objects that own a trigger whose meaning depends on the slide's place in its
    /// scene (a layout's Next Scene button): each slide gets its own copy, over its
    /// picture background and under its own objects.
    pub(crate) per_slide: Vec<Value>,
    /// The interactive groups those copies belong to.
    pub(crate) per_slide_groups: Vec<Value>,
    /// Slide number → the triggers converted for that slide, added before the slide's
    /// own: the scene-relative ones (`triggers::scene_relative`), and every trigger
    /// that names a copied object.
    pub(crate) per_slide_triggers: HashMap<usize, Vec<Value>>,
    /// The ids of the copied objects and groups.
    pub(crate) moved: HashSet<String>,
}

/// Name the slide's master and add what the master gives each slide on its own: the
/// copies of objects that own scene-relative triggers and the triggers converted for
/// slide `slide_no`.
/// A slide already at the object limit (`Limits::max_objects`) gets no copies, nor
/// the triggers that name them; the report says so.
pub(crate) fn place_on_slide(
    cx: &mut Ctx<'_>,
    slide: &mut Value,
    master: Option<&str>,
    parts: &MasterParts,
    slide_no: usize,
) {
    let Value::Object(s) = slide else { return };
    if let Some(mid) = master {
        s.insert("master".into(), json!(mid));
    }
    let mut copies = !parts.per_slide.is_empty();
    if copies && let Some(Value::Array(objs)) = s.get_mut("objects") {
        let total = objs
            .len()
            .saturating_add(parts.per_slide.len())
            .saturating_add(parts.per_slide_groups.len());
        if total > cx.limits.max_objects {
            copies = false;
            cx.report.note(
                Some(slide_no),
                NoteKind::Object,
                "master or layout objects not copied onto a slide at the object limit",
            );
        } else {
            let at = usize::from(objs.first().is_some_and(super::slides::is_background));
            objs.splice(at..at, parts.per_slide.iter().cloned());
        }
    }
    if copies
        && !parts.per_slide_groups.is_empty()
        && let Value::Array(list) = s.entry("groups").or_insert_with(|| json!([]))
    {
        list.extend(parts.per_slide_groups.iter().cloned());
    }
    let Some(trigs) = parts.per_slide_triggers.get(&slide_no) else {
        return;
    };
    let trigs: Vec<Value> = trigs
        .iter()
        .filter(|t| copies || !mentions(t, &parts.moved))
        .cloned()
        .collect();
    if !trigs.is_empty()
        && let Value::Array(list) = s.entry("triggers").or_insert_with(|| json!([]))
    {
        list.splice(0..0, trigs);
    }
}

/// Whether a converted master trigger names a layer: a master has none, so such a
/// trigger cannot play there.
fn names_a_layer(t: &Value) -> bool {
    let action = t.get("action");
    action
        .and_then(|a| a.get("action"))
        .and_then(Value::as_str)
        .is_some_and(|a| matches!(a, "show_layer" | "hide_layer"))
        || action
            .and_then(|a| a.get("timeline"))
            .is_some_and(|tl| tl.get("layer").is_some())
        || t.get("when").and_then(|w| w.get("layer")).is_some()
}

/// Whether any string in `v` (at most 10 000 values visited) is one of `ids`.
fn mentions(v: &Value, ids: &HashSet<String>) -> bool {
    let mut stack = vec![v];
    let mut visited = 0usize;
    while let Some(v) = stack.pop() {
        visited += 1;
        if visited > 10_000 {
            return false;
        }
        match v {
            Value::String(s) if ids.contains(s) => return true,
            Value::Array(a) => stack.extend(a.iter()),
            Value::Object(m) => stack.extend(m.values()),
            _ => {}
        }
    }
    false
}

/// A Story master and one of its layouts, for the slides `slide_nos` made from the
/// layout. The CourseCraft master gets the master's objects under the layout's (the
/// published player shows both, whatever `showMasterSp` says), their groups, and the
/// master's triggers, then the layout's, then those its objects own. A trigger that
/// jumps to the next or previous scene resolves from each slide's own scene, so it is
/// converted for each slide and goes on the slide, with the object that owns it.
pub(crate) fn convert(
    cx: &mut Ctx<'_>,
    (master, layout): (&Item, &Item),
    slide_nos: &[usize],
    id: &str,
    (palette, fonts): (&Palette, &Fonts),
    background: &Background,
) -> MasterParts {
    let first_slide = slide_nos.first().copied().unwrap_or(1);
    let mut scx = SlideCx::new(first_slide, palette, fonts);
    scx.in_master = true;
    let mut objs = objects::surface(cx, &mut scx, master.child("shapeLst"), None);
    objs.extend(objects::surface(
        cx,
        &mut scx,
        layout.child("shapeLst"),
        None,
    ));
    timeline::attach_paths(cx, &mut scx, &mut [&mut objs]);
    let own: Vec<PendingTrigger<'_>> = [master, layout]
        .into_iter()
        .flat_map(objects::trigger_list)
        .map(|trig| PendingTrigger {
            layer: None,
            owner: None,
            choice: None,
            trig,
        })
        .collect();
    scx.triggers.splice(0..0, own);
    let pending: Vec<PendingTrigger<'_>> = std::mem::take(&mut scx.triggers)
        .into_iter()
        .filter(|p| p.layer.is_none() && p.choice.is_none())
        .collect();
    // Objects (or interactive groups) owning a scene-relative trigger go to each slide,
    // with every member of such a group.
    let mut owners: HashSet<String> = pending
        .iter()
        .filter(|p| triggers::scene_relative(p))
        .filter_map(|p| p.owner.clone())
        .collect();
    // An owner inside a group (a button and its state icons) takes the whole group, so
    // no member or group record is left behind on the master.
    let owner_groups: Vec<String> = objs
        .iter()
        .filter(|o| {
            o.get("id")
                .and_then(Value::as_str)
                .is_some_and(|i| owners.contains(i))
        })
        .filter_map(|o| o.get("group").and_then(Value::as_str).map(str::to_string))
        .collect();
    owners.extend(owner_groups);
    // What the copies would cost: the moved objects, their groups and the triggers
    // that go with them, on every slide. A layout over the budget keeps its objects on
    // the master and its scene jumps are reported instead.
    let owned_by = |o: &Value, owners: &HashSet<String>| {
        [o.get("id"), o.get("group")]
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .any(|i| owners.contains(i))
    };
    let per_slide_cost = objs
        .iter()
        .filter(|o| owned_by(o, &owners))
        .count()
        .saturating_add(owners.len())
        .saturating_add(
            pending
                .iter()
                .filter(|p| {
                    triggers::scene_relative(p)
                        || p.owner.as_ref().is_some_and(|o| owners.contains(o))
                })
                .count(),
        );
    let budget = cx.limits.max_master_copies;
    let over = per_slide_cost.saturating_mul(slide_nos.len()) > budget;
    if over {
        owners.clear();
    }
    let mut copied = 0usize;
    let (per_slide, objs): (Vec<Value>, Vec<Value>) =
        objs.into_iter().partition(|o| owned_by(o, &owners));
    let mut moved: HashSet<String> = per_slide
        .iter()
        .filter_map(|o| o.get("id").and_then(Value::as_str).map(str::to_string))
        .collect();
    let moved_groups: HashSet<&str> = per_slide
        .iter()
        .filter_map(|o| o.get("group").and_then(Value::as_str))
        .collect();
    let (per_slide_groups, rest): (Vec<Value>, Vec<Value>) =
        std::mem::take(&mut scx.groups).into_iter().partition(|g| {
            g.get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| moved_groups.contains(id))
        });
    moved.extend(
        per_slide_groups
            .iter()
            .filter_map(|g| g.get("id").and_then(Value::as_str).map(str::to_string)),
    );
    let info = SlideInfo {
        layer_ids: &[],
        slide_g: None,
        has_question: false,
        choices: &HashMap::new(),
    };
    let layer_note =
        "master or layout trigger that names a layer, left out on every slide made from the layout";
    let mut trigs = Vec::new();
    let mut per_slide_triggers: HashMap<usize, Vec<Value>> = HashMap::new();
    copied = copied.saturating_add(
        per_slide
            .len()
            .saturating_add(per_slide_groups.len())
            .saturating_mul(slide_nos.len()),
    );
    let too_many = "master or layout trigger that jumps to the next or previous scene, left out: the layout is used by too many slides to copy it onto each";
    for p in &pending {
        if over && triggers::scene_relative(p) {
            cx.report
                .note(Some(first_slide), NoteKind::Trigger, too_many);
            continue;
        }
        if triggers::scene_relative(p) {
            // Converted as on each slide, so its notes name every slide too.
            for &n in slide_nos {
                scx.slide_no = n;
                for t in triggers::convert(cx, &scx, &info, p) {
                    if names_a_layer(&t) {
                        cx.report.note(Some(n), NoteKind::Trigger, layer_note);
                    } else if copied >= budget {
                        cx.report.note(Some(n), NoteKind::Trigger, too_many);
                    } else {
                        copied = copied.saturating_add(1);
                        per_slide_triggers.entry(n).or_default().push(t);
                    }
                }
            }
            scx.slide_no = first_slide;
            continue;
        }
        for t in triggers::convert(cx, &scx, &info, p) {
            if names_a_layer(&t) {
                cx.report
                    .note(Some(first_slide), NoteKind::Trigger, layer_note);
            } else if mentions(&t, &moved) {
                for &n in slide_nos {
                    if copied >= budget {
                        cx.report.note(
                            Some(n),
                            NoteKind::Trigger,
                            "trigger of a master or layout object copied onto too many slides",
                        );
                        continue;
                    }
                    copied = copied.saturating_add(1);
                    per_slide_triggers.entry(n).or_default().push(t.clone());
                }
            } else {
                trigs.push(t);
            }
        }
    }
    let mut parts = MasterParts {
        master: None,
        per_slide,
        per_slide_groups,
        per_slide_triggers,
        moved,
    };
    if objs.is_empty() && trigs.is_empty() {
        return parts;
    }
    let used_groups: HashSet<&str> = objs
        .iter()
        .filter_map(|o| o.get("group").and_then(Value::as_str))
        .collect();
    let groups: Vec<Value> = rest
        .into_iter()
        .filter(|g| {
            g.get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| used_groups.contains(id))
        })
        .collect();
    let name = [layout, master]
        .iter()
        .filter_map(|e| e.attr("name"))
        .map(str::trim)
        .find(|n| !n.is_empty())
        .unwrap_or("Master");
    let mut s = Map::new();
    s.insert("id".into(), json!(id));
    s.insert(
        "title".into(),
        json!(name.chars().take(200).collect::<String>()),
    );
    background.apply(&mut s);
    s.insert("objects".into(), Value::Array(objs));
    if !groups.is_empty() {
        s.insert("groups".into(), Value::Array(groups));
    }
    if !trigs.is_empty() {
        s.insert("triggers".into(), Value::Array(trigs));
    }
    parts.master = Some(Value::Object(s));
    parts
}
