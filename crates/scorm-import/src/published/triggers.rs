//! Triggers of a published slide (M84 Task 6): events of the slide, its layers, timeline ticks
//! and objects, with their actions, action groups and conditions, as CourseCraft triggers
//! (`docs/spec/triggers.md`).
//!
//! - Every published action becomes its own trigger, in order, under the conditions of the
//!   `if_action`s around it ([`super::conditions`]): `thenActions` under the condition,
//!   `elseActions` under its opposite.
//! - `exe_actiongroup` inlines the group's actions, to [`MAX_ACTION_DEPTH`] levels; a group that
//!   is already being expanded is cut, so cycles end.
//! - The machinery Storyline generates (player and frame actions, built-in state groups, the
//!   question groups our questions replace, the private variables behind states) is left out
//!   with one count note per slide.
//! - A trigger that names an object, group or layer the rebuild left out is dropped and
//!   counted, as is any event or action CourseCraft has no match for.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde_json::{Map, Value, json};

use coursecraft_course::ValueKind;

use super::conditions::{self, Cond, VarRef, variable};
use super::course::{Build, SlideCx, bare_slide_id, is_generated};
use super::limits::{MAX_ACTION_DEPTH, MAX_TRIGGERS_PER_SLIDE};
use super::states::{StateName, state_name};
use super::timeline::{self, is_state_machinery, list, object_ref};

/// Most actions expanded on one slide, inlined groups counted each time.
const MAX_EXPANDED_ACTIONS: usize = 50_000;
/// Deepest `if_action` nesting read.
const MAX_IF_DEPTH: usize = 64;
/// Deepest object nesting walked for events.
const MAX_OBJECT_DEPTH: usize = 32;
/// Most triggers one event of a plain group or one drop event fans out to.
const MAX_FAN_OUT: usize = 64;
/// Most `$DropTargetId` tests read from one drop event.
const MAX_DROP_SCAN: usize = 10_000;
/// Most condition nodes one trigger's condition may hold.
const MAX_CONDITION_NODES: usize = 256;
/// Most condition nodes read, built and copied on one slide.
const MAX_SLIDE_CONDITION_NODES: usize = 500_000;
/// Most states an object keeps (the course limit).
const MAX_STATES: usize = coursecraft_course::MAX_STATES_PER_OBJECT;

/// The one count note for generated machinery.
const MACHINERY: &str = "actions Storyline generates for its player, object states and questions (CourseCraft has its own)";
/// Why a trigger was dropped: one count note per reason and slide.
const GONE: &str = "triggers that name an object, group or layer that was left out";
const NO_EVENT: &str = "triggers on events CourseCraft has no match for";
const NO_ACTION: &str = "triggers with actions CourseCraft has no match for";
const NO_CONDITION: &str = "triggers under a condition CourseCraft cannot express";
const NO_SLIDE: &str = "triggers that jump to a slide that was not imported";
const NO_STATE: &str = "triggers that change an object to a state it does not have";
const NO_VARIABLE: &str = "triggers that change a variable that was not imported";
const NO_DROP: &str = "triggers on drops onto no known target, or of a group";
const PLAYER: &str = "triggers on the player's own buttons";
const DEEP: &str = "action groups nested past the limit of 16";
const LOOPS: &str = "action groups that call themselves (the loop was cut)";
const BUDGET: &str = "actions past the limit of 50,000 expanded per slide";
const BIG: &str =
    "triggers whose conditions are too large (over 256 parts, or past 500,000 parts per slide)";
const LIMIT: &str = "triggers past the limit of 2,000 per slide";
const BAD: &str = "triggers that could not be converted";

/// What the trigger build of one slide knows and records. Lives in [`SlideCx::trig`].
#[derive(Debug, Default)]
pub(crate) struct TriggerCx {
    targets: Targets,
    /// Triggers made on this slide.
    made: usize,
    /// Actions expanded on this slide.
    expanded: usize,
    /// Condition nodes read, built and copied on this slide.
    cond_nodes: usize,
    /// Course ids a trigger changes to a state other than `hidden`.
    shown: HashSet<String>,
    /// Objects a trigger disables or tests for `disabled` that need that state defined.
    needs_disabled: BTreeSet<String>,
    /// Layer course id → (shown with `hideOthers: never`, shown otherwise).
    hide_others: HashMap<String, (bool, bool)>,
    /// Which object drops onto which target (course ids), from `ondragconnect`: the questions
    /// make these objects draggable.
    pub(crate) drops: Vec<(String, String)>,
    /// Question evaluations (`eval_interaction`) the question machinery ran: where the
    /// question is submitted.
    pub(crate) evaluations: Vec<Evaluation>,
}

/// An `eval_interaction` found in a trigger: where the learner submits a question.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Evaluation {
    /// The interaction id (`interactions[].id`), bare.
    pub(crate) interaction: String,
    /// The course object or interactive group whose click runs it; `None` for a slide event
    /// (`onsubmitslide`, the player's Submit button).
    pub(crate) object: Option<String>,
    /// The course layer the trigger lives on; `None` for the base layer.
    pub(crate) layer: Option<String>,
}

/// What a trigger may name on the slide: built objects, interactive groups, plain groups and
/// layers.
#[derive(Debug, Default)]
struct Targets {
    objects: HashMap<String, ObjInfo>,
    /// Interactive group id → the states its members define.
    groups: HashMap<String, HashSet<String>>,
    /// Group records (interactive or not) that start hidden.
    hidden_groups: HashSet<String>,
    /// Plain group course id → its member objects (interactive groups among them stand for
    /// their members).
    plain: HashMap<String, Vec<String>>,
    layers: HashSet<String>,
}

#[derive(Debug, Default)]
struct ObjInfo {
    kind: String,
    states: HashSet<String>,
    /// The interactive group the object belongs to.
    group: Option<String>,
    start_ms: u32,
    hidden: bool,
}

/// One layer of built output, as the trigger build reads it.
pub(crate) struct LayerOut<'o> {
    /// The course layer id; `None` for the base layer.
    pub(crate) id: Option<&'o str>,
    pub(crate) objects: &'o [Value],
    pub(crate) groups: &'o [Value],
}

/// Index what triggers may name on the slide, from the built `layers` (base first). Called once
/// every layer's objects are built.
pub(crate) fn prepare(at: &mut SlideCx, layers: &[LayerOut<'_>]) {
    let mut t = Targets::default();
    for l in layers {
        if let Some(id) = l.id {
            t.layers.insert(id.to_owned());
        }
        let records: HashMap<&str, &Value> = l
            .groups
            .iter()
            .filter_map(|g| Some((g.get("id")?.as_str()?, g)))
            .collect();
        for g in l.groups {
            let Some(id) = g.get("id").and_then(Value::as_str) else {
                continue;
            };
            if g.get("initial_state").and_then(Value::as_str) == Some("hidden") {
                t.hidden_groups.insert(id.to_owned());
            }
            if g.get("interactive").and_then(Value::as_bool) == Some(true) {
                t.groups.insert(id.to_owned(), HashSet::new());
            }
        }
        for o in l.objects {
            let Some(id) = o.get("id").and_then(Value::as_str) else {
                continue;
            };
            let states: HashSet<String> = list(o.get("states"))
                .iter()
                .filter_map(|s| s.get("name").and_then(Value::as_str))
                .map(str::to_owned)
                .collect();
            let group = o
                .get("group")
                .and_then(Value::as_str)
                .filter(|g| {
                    records
                        .get(g)
                        .is_some_and(|r| r.get("interactive") == Some(&json!(true)))
                })
                .map(str::to_owned);
            if let Some(g) = &group
                && let Some(set) = t.groups.get_mut(g)
            {
                set.extend(states.iter().cloned());
            }
            let start_ms = o
                .get("timing")
                .and_then(|t| t.get("start_ms"))
                .and_then(Value::as_u64)
                .map_or(0, |ms| u32::try_from(ms).unwrap_or(u32::MAX));
            t.objects.insert(
                id.to_owned(),
                ObjInfo {
                    kind: o
                        .get("kind")
                        .and_then(|k| k.get("type"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    states,
                    group,
                    start_ms,
                    hidden: o.get("initial_state").and_then(Value::as_str) == Some("hidden"),
                },
            );
        }
    }
    // Plain groups: every built object under the group's published path. The sources sorted
    // by path, so each group's members are one range.
    let mut by_path: Vec<(&str, &String)> =
        at.sources.iter().map(|(id, p)| (p.as_str(), id)).collect();
    by_path.sort_unstable();
    for g in &at.groups {
        if t.groups.contains_key(&g.id) || t.objects.contains_key(&g.id) {
            continue;
        }
        let Some(path) = at.sources.get(&g.id) else {
            continue;
        };
        let prefix = format!("{path}.");
        let mut members: Vec<String> = Vec::new();
        let from = by_path.partition_point(|(p, _)| *p < prefix.as_str());
        let mut ids: Vec<&String> = by_path
            .get(from..)
            .unwrap_or_default()
            .iter()
            .take_while(|(p, _)| p.starts_with(&prefix))
            .map(|(_, id)| *id)
            .collect();
        ids.sort();
        for id in ids {
            let Some(info) = t.objects.get(id) else {
                continue;
            };
            let m = info.group.clone().unwrap_or_else(|| id.clone());
            if !members.contains(&m) {
                members.push(m);
            }
        }
        if !members.is_empty() {
            t.plain.insert(g.id.clone(), members);
        }
    }
    at.trig = TriggerCx {
        targets: t,
        ..TriggerCx::default()
    };
}

/// The triggers of the slide `file`: the base layer's (the slide's own events first, then the
/// base layer's events, ticks and objects) and each other layer's, in the order of `layers`.
/// [`prepare`] must have run.
pub(crate) fn build<'v>(
    b: &mut Build<'_, '_>,
    file: &'v Value,
    base: Option<&'v Value>,
    layers: &[(&'v Value, String)],
) -> (Vec<Value>, Vec<Vec<Value>>) {
    let mut all: Vec<&Value> = Vec::new();
    all.extend(base);
    all.extend(layers.iter().map(|(l, _)| *l));
    let mut index: HashMap<String, &Value> = HashMap::new();
    for l in &all {
        for (path, v) in timeline::tree(l) {
            if let Some((_, last)) = path.rsplit_once('.') {
                index.entry(last.to_owned()).or_insert(v);
            }
            index.insert(path, v);
        }
    }
    let file_id = file.get("id").and_then(Value::as_str).map(str::to_owned);
    let mut ex = Ex {
        b,
        file,
        file_id,
        layers: all,
        index,
        sink: None,
    };
    let mut base_out = Vec::new();
    let scope = Scope::default();
    for e in list(file.get("events")) {
        ex.event(e, &Owner::Slide, &scope, &mut base_out);
    }
    if let Some(l) = base {
        ex.layer(l, None, &mut base_out);
    }
    let mut outs = Vec::new();
    for (l, id) in layers {
        let mut out = Vec::new();
        ex.layer(l, Some(id), &mut out);
        outs.push(out);
    }
    (base_out, outs)
}

/// Apply what the slide's triggers need of the built output: a `disabled` state on objects a
/// trigger disables, `hide_other_layers: false` on layers that are only shown beside others,
/// and a note for objects that start hidden with no trigger to show them.
pub(crate) fn finish(
    b: &mut Build<'_, '_>,
    base: &mut [Value],
    layers: &mut [(Map<String, Value>, Vec<Value>)],
) {
    let trig = std::mem::take(&mut b.at.trig);
    let mut hidden = 0usize;
    let mut fix = |objects: &mut [Value]| {
        for o in objects.iter_mut() {
            let Value::Object(m) = o else { continue };
            let Some(id) = m.get("id").and_then(Value::as_str).map(str::to_owned) else {
                continue;
            };
            if trig.needs_disabled.contains(&id) {
                let states = m
                    .entry("states")
                    .or_insert_with(|| Value::Array(Vec::new()));
                if let Value::Array(states) = states
                    && !states
                        .iter()
                        .any(|s| s.get("name") == Some(&json!("disabled")))
                    && states.len() < MAX_STATES
                {
                    states.push(json!({ "name": "disabled" }));
                }
            }
            let group = m.get("group").and_then(Value::as_str);
            let starts_hidden = m.get("initial_state").and_then(Value::as_str) == Some("hidden")
                || group.is_some_and(|g| trig.targets.hidden_groups.contains(g));
            let shown = trig.shown.contains(&id) || group.is_some_and(|g| trig.shown.contains(g));
            if starts_hidden && !shown {
                hidden += 1;
            }
        }
    };
    fix(base);
    for (layer, objects) in layers.iter_mut() {
        fix(objects);
        let id = layer.get("id").and_then(Value::as_str).unwrap_or("");
        if let Some((true, false)) = trig.hide_others.get(id) {
            layer.insert("hide_other_layers".into(), json!(false));
        }
    }
    if hidden > 0 {
        b.slide_note(format!(
            "{hidden} objects start hidden and no rebuilt trigger shows them (Storyline showed \
             them in question review or with triggers that were left out)."
        ));
    }
    b.at.trig.evaluations = trig.evaluations;
    b.at.trig.drops = trig.drops;
}

/// Where the actions being expanded run.
#[derive(Clone, Debug, Default)]
pub(crate) struct Scope {
    /// Dotted published path of the object whose events or action group run (`_this`); `None`
    /// on the slide or a layer.
    pub(crate) this: Option<String>,
    /// The course layer the trigger lives on; `None` for the base layer.
    pub(crate) layer: Option<String>,
    /// The course id of the drop target a `dropped_on` trigger is made for.
    pub(crate) drop_target: Option<String>,
}

/// What an object reference names.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Target {
    Object(String),
    /// An interactive group record.
    Group(String),
    /// A plain group: its members.
    Plain(Vec<String>),
    Layer(String),
    /// Only `_parent` parts: the layer the action runs in.
    Owner,
    /// The slide itself.
    Slide,
    /// Something the rebuild left out or never had.
    Missing,
    /// The player (`_player.…`).
    Player,
}

/// Who owns an event list.
enum Owner {
    Slide,
    Layer,
    Tick(u32),
    /// An object at a dotted path.
    Object(String),
}

/// An action made under a condition.
struct Item {
    cond: Cond,
    action: Value,
    /// For a `show_layer` made from `show_slidelayer`: whether it was `hideOthers: never`.
    never: Option<bool>,
}

/// What became of one published action.
enum Made {
    Actions(Vec<Value>),
    Machinery,
    Dropped(&'static str),
}

/// The expansion of one slide's triggers.
pub(crate) struct Ex<'x, 'a, 'p, 'v> {
    pub(crate) b: &'x mut Build<'a, 'p>,
    file: &'v Value,
    file_id: Option<String>,
    layers: Vec<&'v Value>,
    /// Published objects by dotted path and by bare id.
    index: HashMap<String, &'v Value>,
    /// While set, real actions are only counted as left out for this reason (their event has
    /// no match).
    sink: Option<&'static str>,
}

impl<'v> Ex<'_, '_, '_, 'v> {
    fn left_out(&mut self, what: &'static str, n: usize) {
        self.b.at.left_out(what, n);
    }

    /// A layer's events, its ticks, and the events of its objects and audio.
    fn layer(&mut self, layer: &'v Value, id: Option<&str>, out: &mut Vec<Value>) {
        let scope = Scope {
            layer: id.map(str::to_owned),
            ..Scope::default()
        };
        for e in list(layer.get("events")) {
            self.event(e, &Owner::Layer, &scope, out);
        }
        for e in list(layer.get("timeline").and_then(|t| t.get("events"))) {
            if e.get("kind").and_then(Value::as_str) != Some("ontimelinetick") {
                continue;
            }
            let ms = e.get("time").and_then(timeline::number).map_or(0, |t| {
                t.clamp(0.0, f64::from(coursecraft_course::MAX_TIMELINE_DURATION_MS))
                    .round() as u32
            });
            self.event(e, &Owner::Tick(ms), &scope, out);
        }
        self.objects(list(layer.get("objects")), "", &scope, 0, out);
        for a in list(layer.get("audiolib")) {
            if let Some(id) = a.get("id").and_then(Value::as_str) {
                let scope = Scope {
                    this: Some(id.to_owned()),
                    ..scope.clone()
                };
                for e in list(a.get("events")) {
                    self.event(e, &Owner::Object(id.to_owned()), &scope, out);
                }
            }
        }
    }

    fn objects(
        &mut self,
        objs: &'v [Value],
        path: &str,
        scope: &Scope,
        depth: usize,
        out: &mut Vec<Value>,
    ) {
        if depth > MAX_OBJECT_DEPTH {
            return;
        }
        for o in objs {
            let id = o
                .get("id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty());
            let Some(id) = id else {
                self.objects(list(o.get("objects")), path, scope, depth + 1, out);
                continue;
            };
            let here = if path.is_empty() {
                id.to_owned()
            } else {
                format!("{path}.{id}")
            };
            let inner = Scope {
                this: Some(here.clone()),
                ..scope.clone()
            };
            for e in list(o.get("events")) {
                self.event(e, &Owner::Object(here.clone()), &inner, out);
            }
            self.objects(list(o.get("objects")), &here, scope, depth + 1, out);
        }
    }

    /// One event: its actions expanded, then one trigger per action and per `when`.
    fn event(&mut self, e: &'v Value, owner: &Owner, scope: &Scope, out: &mut Vec<Value>) {
        let kind = e.get("kind").and_then(Value::as_str).unwrap_or("");
        let actions: Vec<&'v Value> = list(e.get("actions"))
            .iter()
            .filter(|a| {
                // Ticks: show, hide and media timing are the objects' own timing.
                !matches!(owner, Owner::Tick(_))
                    || !matches!(
                        a.get("kind").and_then(Value::as_str),
                        Some("show" | "hide" | "media_play" | "media_seek" | "set_volume")
                    )
            })
            .collect();
        if actions.is_empty() {
            return;
        }
        if kind == "ondragconnect"
            && let Owner::Object(path) = owner
        {
            self.drop_event(&actions, path, scope, out);
            return;
        }
        match self.whens(kind, owner, e, scope) {
            Ok(whens) => {
                let items = self.expand_list(&actions, scope, Some(&Cond::True));
                for when in &whens {
                    for item in &items {
                        self.push(out, when, item);
                    }
                }
            }
            Err(why) => self.count_only(&actions, scope, why),
        }
    }

    /// Expand `actions` only to count what they would have made, as left out for `why`.
    /// Nothing they would show or change is recorded.
    fn count_only(&mut self, actions: &[&'v Value], scope: &Scope, why: &'static str) {
        let evaluations = self.b.at.trig.evaluations.len();
        self.sink = Some(why);
        let _ = self.expand_list(actions, scope, Some(&Cond::True));
        self.sink = None;
        self.b.at.trig.evaluations.truncate(evaluations);
    }

    /// `ondragconnect`: one set of triggers per drop target its conditions test.
    fn drop_event(
        &mut self,
        actions: &[&'v Value],
        path: &str,
        scope: &Scope,
        out: &mut Vec<Value>,
    ) {
        let mut names: Vec<String> = Vec::new();
        let mut seen = 0usize;
        for a in actions {
            drop_targets(a, &mut names, &mut seen, 0);
        }
        let mut targets: Vec<String> = Vec::new();
        for n in names {
            // `dropped_on` names objects only.
            if let Target::Object(id) = self.target(&n, scope)
                && !targets.contains(&id)
                && targets.len() < MAX_FAN_OUT
            {
                targets.push(id);
            }
        }
        let object = match self.target(path, scope) {
            Target::Object(id) => Some(id),
            _ => None,
        };
        let Some(object) = object.filter(|_| !targets.is_empty()) else {
            self.count_only(actions, scope, NO_DROP);
            return;
        };
        for t in &targets {
            let pair = (object.clone(), t.clone());
            let drops = &mut self.b.at.trig.drops;
            if !drops.contains(&pair) && drops.len() < 4 * MAX_FAN_OUT {
                drops.push(pair);
            }
        }
        for t in targets {
            let inner = Scope {
                drop_target: Some(t.clone()),
                ..scope.clone()
            };
            let items = self.expand_list(actions, &inner, Some(&Cond::True));
            let when = json!({ "event": "dropped_on", "object": object, "target": t });
            for item in &items {
                self.push(out, &when, item);
            }
        }
    }

    /// The `when`s of event `kind` owned by `owner`, or why it has none.
    fn whens(
        &mut self,
        kind: &str,
        owner: &Owner,
        e: &Value,
        scope: &Scope,
    ) -> Result<Vec<Value>, &'static str> {
        let layer = |mut m: Map<String, Value>| {
            if let Some(l) = &scope.layer {
                m.insert("layer".into(), json!(l));
            }
            Value::Object(m)
        };
        let starts = || {
            let mut m = Map::new();
            m.insert("event".into(), json!("timeline_starts"));
            m
        };
        match owner {
            Owner::Slide | Owner::Layer => match kind {
                "onslidestart" | "ontransitionin" => Ok(vec![layer(starts())]),
                "ontimelinecomplete" => {
                    let mut m = Map::new();
                    m.insert("event".into(), json!("timeline_ends"));
                    Ok(vec![layer(m)])
                }
                "onsubmitslide" if matches!(owner, Owner::Slide) => {
                    Ok(vec![json!({ "event": "submit" })])
                }
                "onnextslide" | "onprevslide" | "onobjectevent" => Err(PLAYER),
                _ => Err(NO_EVENT),
            },
            Owner::Tick(ms) => {
                if *ms == 0 {
                    return Ok(vec![layer(starts())]);
                }
                let mut m = Map::new();
                m.insert("event".into(), json!("timeline_reaches"));
                m.insert("ms".into(), json!(ms));
                Ok(vec![layer(m)])
            }
            Owner::Object(path) => {
                let target = self.target(path, scope);
                let pointer = |event: &str| -> Result<Vec<Value>, &'static str> {
                    let ids: Vec<String> = match &target {
                        Target::Object(id) | Target::Group(id) => vec![id.clone()],
                        Target::Plain(members) => {
                            members.iter().take(MAX_FAN_OUT).cloned().collect()
                        }
                        _ => return Err(GONE),
                    };
                    Ok(ids
                        .into_iter()
                        .map(|id| json!({ "event": event, "object": id }))
                        .collect())
                };
                match kind {
                    "onrelease" => pointer("click"),
                    "onrollover" => pointer("hover_start"),
                    "onrollout" => pointer("hover_end"),
                    "onmediacomplete" => match &target {
                        Target::Object(id) if self.is_media(id) => {
                            Ok(vec![json!({ "event": "media_ends", "object": id })])
                        }
                        Target::Missing => Err(GONE),
                        _ => Err(NO_EVENT),
                    },
                    "onvarchanged" => {
                        let name = e.get("varname").and_then(Value::as_str).unwrap_or("");
                        match variable(name) {
                            r @ (VarRef::Author(_) | VarRef::Builtin(_)) => {
                                match conditions::course_var(self, &r) {
                                    Some((v, _)) => Ok(vec![
                                        json!({ "event": "variable_changes", "variable": v }),
                                    ]),
                                    None => Err(NO_EVENT),
                                }
                            }
                            // A choice toggled: its selected state changes.
                            VarRef::Object("_this", "_checked") => match &target {
                                Target::Object(id) | Target::Group(id) => {
                                    Ok(vec![json!({ "event": "state_changes", "object": id })])
                                }
                                Target::Missing => Err(GONE),
                                _ => Err(NO_EVENT),
                            },
                            _ => Err(NO_EVENT),
                        }
                    }
                    // The object comes on stage: when a trigger shows it, else at its start time.
                    "ontransitionin" => match &target {
                        Target::Object(id) | Target::Group(id) => {
                            if self.starts_hidden(id) {
                                return Ok(vec![
                                    json!({ "event": "state_changes", "object": id, "to": "normal" }),
                                ]);
                            }
                            let ms = self.start_ms(id);
                            if ms == 0 {
                                Ok(vec![layer(starts())])
                            } else {
                                let mut m = Map::new();
                                m.insert("event".into(), json!("timeline_reaches"));
                                m.insert("ms".into(), json!(ms));
                                Ok(vec![layer(m)])
                            }
                        }
                        Target::Missing => Err(GONE),
                        _ => Err(NO_EVENT),
                    },
                    _ => Err(NO_EVENT),
                }
            }
        }
    }

    fn is_media(&self, id: &str) -> bool {
        let t = &self.b.at.trig.targets;
        t.objects
            .get(id)
            .is_some_and(|o| matches!(o.kind.as_str(), "audio" | "video"))
    }

    fn starts_hidden(&self, id: &str) -> bool {
        let t = &self.b.at.trig.targets;
        t.hidden_groups.contains(id)
            || t.objects
                .get(id)
                .is_some_and(|o| o.hidden && o.group.is_none())
    }

    /// The start time of an object, or of a group's earliest member.
    fn start_ms(&self, id: &str) -> u32 {
        let t = &self.b.at.trig.targets;
        if let Some(o) = t.objects.get(id) {
            return o.start_ms;
        }
        t.objects
            .values()
            .filter(|o| o.group.as_deref() == Some(id))
            .map(|o| o.start_ms)
            .min()
            .unwrap_or(0)
    }

    /// Add a trigger, within the slide limit.
    fn push(&mut self, out: &mut Vec<Value>, when: &Value, item: &Item) {
        if self.b.at.trig.made >= MAX_TRIGGERS_PER_SLIDE {
            self.left_out(LIMIT, 1);
            return;
        }
        let mut t = Map::new();
        t.insert("action".into(), item.action.clone());
        t.insert("when".into(), when.clone());
        match &item.cond {
            Cond::True => {}
            Cond::False => return,
            Cond::Expr(c) => {
                if conditions::size(c, MAX_CONDITION_NODES + 1) > MAX_CONDITION_NODES {
                    self.left_out(BIG, 1);
                    return;
                }
                if conditions::depth(c) > conditions::MAX_CONDITION_DEPTH {
                    self.left_out(NO_CONDITION, 1);
                    return;
                }
                t.insert("condition".into(), c.clone());
            }
        }
        let t = Value::Object(t);
        if serde_json::from_value::<coursecraft_course::Trigger>(t.clone()).is_err() {
            self.left_out(BAD, 1);
            return;
        }
        self.b.at.trig.made += 1;
        self.record(&t, item.never);
        out.push(t);
    }

    /// What a kept trigger needs of the built output: objects it shows (for the hidden-objects
    /// note), `disabled` states it names, how its layer shows, drop triggers.
    fn record(&mut self, t: &Value, never: Option<bool>) {
        let trig = &mut self.b.at.trig;
        let a = &t["action"];
        let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
        match a.get("action").and_then(Value::as_str) {
            Some("change_state") => {
                if let (Some(o), Some(st)) = (text(a, "object"), text(a, "state")) {
                    if st == "disabled" && trig.targets.objects.contains_key(&o) {
                        trig.needs_disabled.insert(o.clone());
                    }
                    if st != "hidden" {
                        trig.shown.insert(o);
                    }
                }
            }
            Some("show_layer") => {
                if let Some(l) = text(a, "layer") {
                    let slot = trig.hide_others.entry(l).or_default();
                    if never == Some(true) {
                        slot.0 = true;
                    } else {
                        slot.1 = true;
                    }
                }
            }
            _ => {}
        }
        if let Some(c) = t.get("condition") {
            let mut tested = Vec::new();
            disabled_tests(c, &mut tested, 0);
            for o in tested {
                if trig.targets.objects.contains_key(&o) {
                    trig.needs_disabled.insert(o);
                }
            }
        }
    }

    /// After an `if_action`'s branches were built into `out[start..]` on the stand-in `name`:
    /// when they hold more than one action and change a variable or object state the test
    /// reads, save the test's answer first (`name` false, then true under the test) and keep
    /// the stand-in; otherwise put the test itself back in place of the stand-in.
    fn settle(
        &mut self,
        name: &str,
        test: &Value,
        outer: &Cond,
        start: usize,
        out: &mut Vec<Item>,
    ) {
        let Some(items) = out.get(start..) else {
            return;
        };
        let mut reads = Vec::new();
        reads_of(test, &mut reads, 0);
        let writes = items.iter().any(|i| {
            let a = &i.action;
            let w = match a.get("action").and_then(Value::as_str) {
                Some("set_variable") => a.get("variable"),
                Some("change_state") => a.get("object"),
                _ => None,
            };
            w.and_then(Value::as_str)
                .is_some_and(|w| reads.iter().any(|r| r == w))
        });
        if items.len() > 1 && writes {
            self.b.keep_if_var(name);
            let set = |v: bool| json!({ "action": "set_variable", "variable": name, "op": "assign", "value": v });
            let save = [
                Item {
                    cond: outer.clone(),
                    action: set(false),
                    never: None,
                },
                Item {
                    cond: outer.clone().and(Cond::Expr(test.clone())),
                    action: set(true),
                    never: None,
                },
            ];
            if !self.charge_condition(&save[0].cond) || !self.charge_condition(&save[1].cond) {
                let n = out.len().saturating_sub(start);
                out.truncate(start);
                self.left_out(BIG, n);
                return;
            }
            out.splice(start..start, save);
            return;
        }
        let yes = cond_value(stand_in(name, true));
        let no = cond_value(stand_in(name, false));
        let not_test = cond_value(Cond::Expr(test.clone()).not());
        // Each replacement copies the test: charge every copy to the slide's budget, and leave
        // out an item whose condition grows past the per-trigger size.
        let built = out.split_off(start);
        for mut item in built {
            if let Cond::Expr(v) = &mut item.cond {
                replace(v, &yes, test, 0);
                replace(v, &no, &not_test, 0);
            }
            if !self.charge_condition(&item.cond) {
                self.left_out(BIG, 1);
                continue;
            }
            out.push(item);
        }
    }

    fn expand_list(
        &mut self,
        actions: &[&'v Value],
        scope: &Scope,
        cond: Option<&Cond>,
    ) -> Vec<Item> {
        let mut out = Vec::new();
        let mut stack = Vec::new();
        for a in actions {
            self.expand(
                std::slice::from_ref(*a),
                scope,
                cond,
                0,
                0,
                &mut stack,
                &mut out,
            );
        }
        out
    }

    /// Expand `actions` under `cond` (`None`: under a condition that could not be read, so
    /// real actions are counted as left out). `depth` counts action groups, `ifs` nested
    /// `if_action`s; `stack` holds the groups being expanded.
    #[allow(clippy::too_many_arguments)]
    fn expand(
        &mut self,
        actions: &'v [Value],
        scope: &Scope,
        cond: Option<&Cond>,
        depth: usize,
        ifs: usize,
        stack: &mut Vec<String>,
        out: &mut Vec<Item>,
    ) {
        for (i, a) in actions.iter().enumerate() {
            // Stop once the slide's triggers are full: nothing more could be kept.
            if out.len().saturating_add(self.b.at.trig.made) >= MAX_TRIGGERS_PER_SLIDE {
                self.left_out(LIMIT, actions.len() - i);
                return;
            }
            if self.b.at.trig.expanded >= MAX_EXPANDED_ACTIONS {
                self.left_out(BUDGET, 1);
                return;
            }
            // The import-wide budget: one course note once it is spent.
            let Some(left) = self.b.budgets.actions.checked_sub(1) else {
                self.b.budgets.spent = true;
                return;
            };
            self.b.budgets.actions = left;
            self.b.at.trig.expanded += 1;
            match a.get("kind").and_then(Value::as_str).unwrap_or("") {
                "exe_actiongroup" => self.call(a, scope, cond, depth, ifs, stack, out),
                "if_action" => {
                    if ifs >= MAX_IF_DEPTH {
                        self.left_out(NO_CONDITION, 1);
                        continue;
                    }
                    let statement = a
                        .get("condition")
                        .and_then(|c| c.get("statement"))
                        .unwrap_or(&Value::Null);
                    let then = list(a.get("thenActions"));
                    let other = list(a.get("elseActions"));
                    // Read the condition only when a branch has something to run under it.
                    let read = if cond.is_some() && (!then.is_empty() || !other.is_empty()) {
                        conditions::read(self, statement, scope)
                    } else {
                        None
                    };
                    // A test over the per-trigger size can never be kept: it would only be
                    // copied into every item of its branches.
                    if let Some(Cond::Expr(test)) = &read
                        && conditions::size(test, MAX_CONDITION_NODES + 1) > MAX_CONDITION_NODES
                    {
                        self.left_out(BIG, then.len() + other.len());
                        continue;
                    }
                    // Each action becomes its own trigger, which tests again when it runs. The
                    // branches are built on a stand-in for the test; `settle` then keeps the test
                    // itself, or its answer saved first in a generated variable when the
                    // branches change what it reads.
                    let snap = match (&read, cond) {
                        (Some(Cond::Expr(_)), Some(_)) if self.sink.is_none() => {
                            Some(self.b.next_if_var())
                        }
                        _ => None,
                    };
                    let start = out.len();
                    for (branch, yes) in [(then, true), (other, false)] {
                        if branch.is_empty() {
                            continue;
                        }
                        let c = match (cond, &read) {
                            (Some(outer), Some(c)) => {
                                let c = match &snap {
                                    Some(name) => stand_in(name, yes),
                                    None if yes => c.clone(),
                                    None => c.clone().not(),
                                };
                                let both = outer.clone().and(c);
                                if self.charge_condition(&both) {
                                    Some(both)
                                } else {
                                    self.left_out(BIG, branch.len());
                                    continue;
                                }
                            }
                            _ => None,
                        };
                        if c == Some(Cond::False) {
                            continue;
                        }
                        self.expand(branch, scope, c.as_ref(), depth, ifs + 1, stack, out);
                    }
                    if let (Some(name), Some(Cond::Expr(test)), Some(outer)) = (snap, &read, cond) {
                        self.settle(&name, test, outer, start, out);
                    }
                }
                _ => match self.action(a, scope) {
                    Made::Actions(list) => {
                        for action in list {
                            match (self.sink, cond) {
                                (Some(why), _) => self.left_out(why, 1),
                                (None, Some(c)) => {
                                    if self.charge_condition(c) {
                                        let never = (a.get("kind")
                                            == Some(&json!("show_slidelayer")))
                                        .then(|| {
                                            a.get("hideOthers").and_then(Value::as_str)
                                                == Some("never")
                                        });
                                        out.push(Item {
                                            cond: c.clone(),
                                            action,
                                            never,
                                        });
                                    } else {
                                        self.left_out(BIG, 1);
                                    }
                                }
                                (None, None) => self.left_out(NO_CONDITION, 1),
                            }
                        }
                    }
                    Made::Machinery => self.left_out(MACHINERY, 1),
                    Made::Dropped(why) => self.left_out(self.sink.unwrap_or(why), 1),
                },
            }
        }
    }

    /// Charge the nodes of `c` to the slide's condition budget. `false` when `c` is over the
    /// per-trigger size or the slide budget is spent.
    fn charge_condition(&mut self, c: &Cond) -> bool {
        let n = match c {
            Cond::Expr(v) => conditions::size(v, MAX_CONDITION_NODES + 1),
            _ => 1,
        };
        if n > MAX_CONDITION_NODES {
            return false;
        }
        self.charge_nodes(n)
    }

    /// Charge `n` condition nodes to the slide's and the import's budgets; `false` once
    /// either is spent.
    pub(crate) fn charge_nodes(&mut self, n: usize) -> bool {
        let budgets = &mut self.b.budgets;
        let Some(left) = budgets.cond_nodes.checked_sub(n) else {
            budgets.cond_nodes = 0;
            budgets.spent = true;
            return false;
        };
        budgets.cond_nodes = left;
        let trig = &mut self.b.at.trig;
        trig.cond_nodes = trig.cond_nodes.saturating_add(n);
        trig.cond_nodes <= MAX_SLIDE_CONDITION_NODES
    }

    /// `exe_actiongroup`: the group's actions inlined, or counted as machinery.
    #[allow(clippy::too_many_arguments)]
    fn call(
        &mut self,
        a: &Value,
        scope: &Scope,
        cond: Option<&Cond>,
        depth: usize,
        ifs: usize,
        stack: &mut Vec<String>,
        out: &mut Vec<Item>,
    ) {
        let id = a.get("id").and_then(Value::as_str).unwrap_or("");
        let scope_ref = a
            .get("scopeRef")
            .and_then(|s| s.get("value"))
            .and_then(Value::as_str);
        let Some((key, owner, actions)) = self.group(id, scope_ref, scope) else {
            self.left_out(MACHINERY, 1);
            return;
        };
        if depth >= MAX_ACTION_DEPTH {
            self.left_out(DEEP, 1);
            return;
        }
        if stack.contains(&key) {
            self.left_out(LOOPS, 1);
            return;
        }
        stack.push(key);
        let inner = Scope {
            this: owner,
            ..scope.clone()
        };
        self.expand(actions, &inner, cond, depth + 1, ifs, stack, out);
        stack.pop();
    }

    /// The action group `id` (`Name`, `_this.Name`, `<object>.Name`, `_parent.<object>.Name`)
    /// run with `scopeRef`: its key for cycle checks, the dotted path of its owner object (the
    /// new `_this`), and its actions. `None` for machinery and for groups that cannot be found.
    #[allow(clippy::type_complexity)]
    fn group(
        &self,
        id: &str,
        scope_ref: Option<&str>,
        scope: &Scope,
    ) -> Option<(String, Option<String>, &'v [Value])> {
        let parts: Vec<&str> = id.split('.').filter(|p| !p.is_empty()).collect();
        let (name, qual) = parts.split_last()?;
        if machinery_group(name) || matches!(qual.first(), Some(&("_player" | "_children"))) {
            return None;
        }
        let qual: Vec<&str> = qual
            .iter()
            .copied()
            .skip_while(|p| *p == "_parent")
            .collect();
        let owner_path: Option<String> = if !qual.is_empty() {
            self.object_path(&qual.join("."), scope)
        } else if let Some(r) = scope_ref {
            let r: Vec<&str> = r.split('.').skip_while(|p| *p == "_parent").collect();
            self.object_path(&r.join("."), scope)
        } else {
            scope.this.clone()
        };
        let groups_of = |v: &'v Value| -> Option<&'v [Value]> {
            v.get("actionGroups")?
                .get(*name)
                .map(|g| list(g.get("actions")))
        };
        if let Some(path) = &owner_path
            && let Some(v) = self.index.get(path).copied()
            && let Some(actions) = groups_of(v)
        {
            return Some((format!("{path}#{name}"), Some(path.clone()), actions));
        }
        if qual.is_empty() || self.file_id.as_deref() == Some(qual.join(".").as_str()) {
            if let Some(actions) = groups_of(self.file) {
                return Some((format!("#{name}"), None, actions));
            }
            for l in &self.layers {
                if let Some(actions) = groups_of(l) {
                    return Some((format!("layer#{name}"), None, actions));
                }
            }
        }
        None
    }

    /// The dotted path of the published object a relative reference names: `_this` (with any
    /// tail) from the scope, else the reference itself when it names an object.
    fn object_path(&self, r: &str, scope: &Scope) -> Option<String> {
        let r = match r.strip_prefix("_this") {
            Some("") => return scope.this.clone(),
            Some(rest) => format!("{}{rest}", scope.this.as_deref()?),
            None => r.to_owned(),
        };
        if self.index.contains_key(&r) {
            return Some(r);
        }
        let last = r.rsplit('.').next()?;
        self.index.contains_key(last).then(|| last.to_owned())
    }

    /// What the object reference `r` names, from `scope`.
    pub(crate) fn target(&self, r: &str, scope: &Scope) -> Target {
        let parts: Vec<&str> = r.split('.').filter(|p| !p.is_empty()).collect();
        if parts.first() == Some(&"_player") {
            return Target::Player;
        }
        let rest: Vec<&str> = parts
            .iter()
            .copied()
            .skip_while(|p| *p == "_parent")
            .collect();
        if rest.is_empty() {
            return Target::Owner;
        }
        let key = if rest[0] == "_this" {
            match (&scope.this, rest.len()) {
                (None, 1) => return Target::Owner,
                (None, _) => rest[1..].join("."),
                (Some(t), 1) => t.clone(),
                (Some(t), _) => format!("{t}.{}", rest[1..].join(".")),
            }
        } else {
            rest.join(".")
        };
        if self.file_id.as_deref() == Some(key.as_str()) {
            return Target::Slide;
        }
        let ids = &self.b.at.ids;
        let id = ids
            .get(&key)
            .or_else(|| key.rsplit('.').next().and_then(|l| ids.get(l)));
        let Some(id) = id else {
            return Target::Missing;
        };
        let t = &self.b.at.trig.targets;
        if t.layers.contains(id) {
            Target::Layer(id.clone())
        } else if let Some(o) = t.objects.get(id) {
            match &o.group {
                Some(g) => Target::Group(g.clone()),
                None => Target::Object(id.clone()),
            }
        } else if t.groups.contains_key(id) {
            Target::Group(id.clone())
        } else if let Some(m) = t.plain.get(id) {
            Target::Plain(m.clone())
        } else {
            Target::Missing
        }
    }

    /// The course id of an object or interactive group reference.
    pub(crate) fn target_id(&self, r: &str, scope: &Scope) -> Option<String> {
        match self.target(r, scope) {
            Target::Object(id) | Target::Group(id) => Some(id),
            _ => None,
        }
    }

    /// Whether `state` can be named on `id` (an object or interactive group). `disabled` is
    /// added to an object that lacks it when it fits.
    fn has_state(&mut self, id: &str, state: &str) -> bool {
        if matches!(state, "normal" | "hidden") {
            return true;
        }
        let trig = &mut self.b.at.trig;
        if let Some(states) = trig.targets.groups.get(id) {
            return state == "disabled" || states.contains(state);
        }
        let Some(o) = trig.targets.objects.get_mut(id) else {
            return false;
        };
        if o.states.contains(state) {
            return true;
        }
        if state == "disabled" && o.states.len() < MAX_STATES {
            // Defined from here on; `finish` adds it to objects a kept trigger names.
            o.states.insert(state.to_owned());
            return true;
        }
        false
    }

    /// `object_state` of the object reference `r`, or a constant when it never has `state`.
    /// `None` when `r` names no object or interactive group.
    pub(crate) fn object_state(
        &mut self,
        r: &str,
        state: &str,
        is: bool,
        scope: &Scope,
    ) -> Option<Cond> {
        let id = self.target_id(r, scope)?;
        if !self.has_state(&id, state) {
            return Some(conditions::never(is));
        }
        Some(Cond::Expr(
            json!({ "object_state": { "object": id, "state": state, "is": is } }),
        ))
    }

    /// One published action (not a group or an `if_action`) as course actions.
    fn action(&mut self, a: &Value, scope: &Scope) -> Made {
        let kind = a.get("kind").and_then(Value::as_str).unwrap_or("");
        let target = || object_ref(a).unwrap_or("");
        match kind {
            "show" | "hide" => {
                let state = if kind == "show" { "normal" } else { "hidden" };
                match self.target(target(), scope) {
                    Target::Object(id) | Target::Group(id) => self.change_state(vec![id], state),
                    Target::Plain(members) => self.change_state(members, state),
                    Target::Missing => Made::Dropped(GONE),
                    _ => Made::Dropped(NO_ACTION),
                }
            }
            "show_slidelayer" => match self.target(target(), scope) {
                Target::Layer(id) => {
                    Made::Actions(vec![json!({ "action": "show_layer", "layer": id })])
                }
                Target::Missing => Made::Dropped(GONE),
                _ => Made::Dropped(NO_ACTION),
            },
            "hide_slidelayer" => match self.target(target(), scope) {
                Target::Layer(id) => {
                    Made::Actions(vec![json!({ "action": "hide_layer", "layer": id })])
                }
                Target::Owner => match &scope.layer {
                    Some(l) => Made::Actions(vec![json!({ "action": "hide_layer", "layer": l })]),
                    None => Made::Dropped(NO_ACTION),
                },
                Target::Missing => Made::Dropped(GONE),
                _ => Made::Dropped(NO_ACTION),
            },
            "gotoplay" => {
                let id = bare_slide_id(target()).and_then(|s| self.b.slide_ids.get(s));
                match id {
                    Some(id) => Made::Actions(vec![
                        json!({ "action": "jump_to_slide", "target": { "id": id } }),
                    ]),
                    None => Made::Dropped(NO_SLIDE),
                }
            }
            "history_prev" => Made::Actions(vec![
                json!({ "action": "jump_to_slide", "target": "previous" }),
            ]),
            "nextviewedslide" | "playnextdrawslide" => {
                Made::Actions(vec![json!({ "action": "jump_to_slide", "target": "next" })])
            }
            "setobjstate" => self.set_state(a, scope),
            "set_enabled" => {
                let enabled = a.get("enabled");
                if enabled.and_then(|e| e.get("type")).and_then(Value::as_str) == Some("var") {
                    return Made::Dropped(NO_ACTION);
                }
                let on = enabled
                    .and_then(|e| e.get("value"))
                    .is_none_or(super::course::as_bool);
                let state = if on { "normal" } else { "disabled" };
                match self.target(target(), scope) {
                    Target::Object(id) | Target::Group(id) => self.change_state(vec![id], state),
                    Target::Plain(members) => self.change_state(members, state),
                    Target::Missing => Made::Dropped(GONE),
                    _ => Made::Dropped(NO_ACTION),
                }
            }
            "adjustvar" => self.adjust(a),
            "media_play" | "media_pause" | "media_toggle" | "media_seek" => {
                let tag = match kind {
                    "media_play" => "play_media",
                    "media_pause" => "pause_media",
                    "media_toggle" => "toggle_media",
                    _ => {
                        if a.get("position").and_then(timeline::number) != Some(0.0) {
                            return Made::Dropped(NO_ACTION);
                        }
                        "stop_media"
                    }
                };
                match self.target(target(), scope) {
                    Target::Object(id) if self.is_media(&id) => {
                        Made::Actions(vec![json!({ "action": tag, "object": id })])
                    }
                    Target::Missing => Made::Dropped(GONE),
                    _ => Made::Dropped(NO_ACTION),
                }
            }
            "pause_animations" | "resume_timeline" => {
                let tag = if kind == "pause_animations" {
                    "pause_timeline"
                } else {
                    "resume_timeline"
                };
                let r = object_ref(a).unwrap_or("_this");
                // No target, or `_this`, is the trigger's own timeline, also in an object's event.
                let target = if r == "_this" {
                    Target::Owner
                } else {
                    self.target(r, scope)
                };
                let timeline = match target {
                    Target::Owner => None,
                    Target::Slide => Some(json!("slide")),
                    Target::Layer(id) => Some(json!({ "layer": id })),
                    Target::Missing => return Made::Dropped(GONE),
                    _ => return Made::Dropped(NO_ACTION),
                };
                let mut m = Map::new();
                m.insert("action".into(), json!(tag));
                if let Some(t) = timeline {
                    m.insert("timeline".into(), t);
                }
                Made::Actions(vec![Value::Object(m)])
            }
            "open_url" => {
                let url = a.get("url").and_then(Value::as_str).unwrap_or("").trim();
                let ok = ["http://", "https://", "mailto:"]
                    .iter()
                    .any(|p| url.starts_with(p));
                if ok && url.len() <= 2048 {
                    Made::Actions(vec![json!({ "action": "open_url", "url": url })])
                } else {
                    Made::Dropped(NO_ACTION)
                }
            }
            "close_player" => Made::Actions(vec![json!({ "action": "exit_course" })]),
            "set_course_status" => {
                let done = a.get("status").is_none_or(super::course::as_bool);
                let status = if done { "completed" } else { "incomplete" };
                Made::Actions(vec![
                    json!({ "action": "complete_course", "status": status }),
                ])
            }
            "eval_interaction" | "eval_all_unanswered" => {
                if let Some(i) = a
                    .get("id")
                    .and_then(Value::as_str)
                    .or_else(|| object_ref(a))
                    .and_then(|r| r.rsplit('.').next())
                {
                    let object = scope.this.as_deref().and_then(|p| self.target_id(p, scope));
                    let e = Evaluation {
                        interaction: i.to_owned(),
                        object,
                        layer: scope.layer.clone(),
                    };
                    let evals = &mut self.b.at.trig.evaluations;
                    if !evals.contains(&e) && evals.len() < 64 {
                        evals.push(e);
                    }
                }
                Made::Machinery
            }
            "enable_frame_control"
            | "enable_window_control"
            | "set_frame_layout"
            | "set_window_control_layout"
            | "setfocus"
            | "set_volume"
            | "setdrawreview"
            | "resetquiz"
            | "setquizcomplete"
            | "show_prompt"
            | "addchoiceresponse"
            | "addpairresponse" => Made::Machinery,
            "trigger_next_slide"
            | "trigger_prev_slide"
            | "trigger_slide_finish"
            | "trigger_submit_slide"
            | "trigger_submitall_slide"
            | "close_window"
            | "resume_player" => Made::Dropped(PLAYER),
            _ => Made::Dropped(NO_ACTION),
        }
    }

    /// `change_state` of each of `ids` (and of each one's separate text) to `state`.
    fn change_state(&mut self, ids: Vec<String>, state: &str) -> Made {
        let mut out = Vec::new();
        let mut missing = false;
        for id in ids.into_iter().take(MAX_FAN_OUT) {
            if !self.has_state(&id, state) {
                missing = true;
                continue;
            }
            let mut all = vec![id.clone()];
            if let Some(text) = self.b.at.companions.get(&id).cloned()
                && self.b.at.trig.targets.objects.contains_key(&text)
                && self.has_state(&text, state)
            {
                all.push(text);
            }
            for id in all {
                out.push(json!({ "action": "change_state", "object": id, "state": state }));
            }
        }
        if out.is_empty() && missing {
            return Made::Dropped(NO_STATE);
        }
        Made::Actions(out)
    }

    /// `setobjstate`: the state named by `stateRef`.
    fn set_state(&mut self, a: &Value, scope: &Scope) -> Made {
        let state_ref = a.get("stateRef");
        if state_ref
            .and_then(|s| s.get("type"))
            .and_then(Value::as_str)
            == Some("var")
        {
            return Made::Dropped(NO_ACTION);
        }
        let name = state_ref
            .and_then(|s| s.get("value"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let state = match state_name(name) {
            StateName::Normal => "normal".to_owned(),
            StateName::Named(n) => n,
            StateName::Skip => return Made::Dropped(NO_STATE),
        };
        match self.target(object_ref(a).unwrap_or(""), scope) {
            Target::Object(id) | Target::Group(id) => self.change_state(vec![id], &state),
            Target::Plain(members) => self.change_state(members, &state),
            Target::Missing => Made::Dropped(GONE),
            _ => Made::Dropped(NO_ACTION),
        }
    }

    /// `adjustvar` on an author variable as `set_variable`. Private object variables are state
    /// machinery.
    fn adjust(&mut self, a: &Value) -> Made {
        let name = a.get("variable").and_then(Value::as_str).unwrap_or("");
        let n = match variable(name) {
            VarRef::Author(n) => n,
            VarRef::Object(..) | VarRef::Builtin(_) | VarRef::Other => return Made::Machinery,
        };
        let Some(var) = self.b.vars.get(n).cloned() else {
            return if is_generated(n) {
                Made::Machinery
            } else {
                Made::Dropped(NO_VARIABLE)
            };
        };
        let op = match a.get("operator").and_then(Value::as_str).unwrap_or("set") {
            "set" | "assign" => "assign",
            "add" => "add",
            "sub" | "subtract" => "subtract",
            "mul" | "multiply" => "multiply",
            "div" | "divide" => "divide",
            "toggle" => "toggle",
            _ => return Made::Dropped(NO_ACTION),
        };
        let mut m = Map::new();
        m.insert("action".into(), json!("set_variable"));
        m.insert("variable".into(), json!(var.name));
        m.insert("op".into(), json!(op));
        if op == "toggle" {
            if var.kind != ValueKind::Bool {
                return Made::Dropped(NO_ACTION);
            }
            return Made::Actions(vec![Value::Object(m)]);
        }
        let arith = op != "assign";
        if arith && var.kind != ValueKind::Number {
            return Made::Dropped(NO_ACTION);
        }
        let v = a.get("value");
        let ty = v
            .and_then(|v| v.get("type"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let raw = v.and_then(|v| v.get("value")).unwrap_or(&Value::Null);
        let value = match ty {
            "var" => match conditions::course_var(self, &variable(raw.as_str().unwrap_or(""))) {
                Some((src, kind)) if kind == var.kind => json!({ "variable": src }),
                Some(_) => return Made::Dropped(NO_ACTION),
                None => return Made::Dropped(NO_VARIABLE),
            },
            "boolean" | "string" | "number" => {
                let value = conditions::value_of(var.kind, raw);
                if arith && (value.as_f64() == Some(0.0) && op == "divide") {
                    return Made::Dropped(NO_ACTION);
                }
                value
            }
            _ => return Made::Dropped(NO_ACTION),
        };
        m.insert("value".into(), value);
        Made::Actions(vec![Value::Object(m)])
    }
}

/// Action group names Storyline generates: the built-in state groups, the question groups our
/// questions replace (`ReviewInt…`, `AnsweredInt_…`, `DisableChoices_…`, `…_CheckAnswered`,
/// and `<object id>_<interaction id>`), navigation restrictions and player layouts.
fn machinery_group(name: &str) -> bool {
    let id = |s: &str| s.len() == 11 && s.chars().all(|c| c.is_ascii_alphanumeric());
    is_state_machinery(name)
        || name.starts_with("ReviewInt")
        || name.starts_with("AnsweredInt_")
        || name.starts_with("DisableChoices_")
        || name.ends_with("_CheckAnswered")
        || name.starts_with("NavigationRestriction")
        || name.starts_with("SetLayout_")
        || name.split_once('_').is_some_and(|(a, b)| id(a) && id(b))
}

/// The `valueb` of every `$DropTargetId` comparison under `a`.
fn drop_targets(a: &Value, out: &mut Vec<String>, seen: &mut usize, depth: usize) {
    if depth > MAX_IF_DEPTH || *seen > MAX_DROP_SCAN {
        return;
    }
    *seen += 1;
    match a {
        Value::Object(m) => {
            if m.get("valuea").and_then(Value::as_str) == Some("$DropTargetId")
                && let Some(t) = m.get("valueb").and_then(Value::as_str)
                && !out.iter().any(|o| o == t)
            {
                out.push(t.to_owned());
            }
            for v in m.values() {
                drop_targets(v, out, seen, depth + 1);
            }
        }
        Value::Array(items) => {
            for v in items {
                drop_targets(v, out, seen, depth + 1);
            }
        }
        _ => {}
    }
}

/// The stand-in condition for an `if_action`'s test while its branches are built:
/// `name == true` for `then`, its opposite for `else`.
fn stand_in(name: &str, yes: bool) -> Cond {
    let c = Cond::Expr(json!({ "compare": { "variable": name, "op": "eq", "value": true } }));
    if yes { c } else { c.not() }
}

/// Replace every node of `v` equal to `from` by `to`.
fn replace(v: &mut Value, from: &Value, to: &Value, depth: usize) {
    if depth > 2 * conditions::MAX_CONDITION_DEPTH {
        return;
    }
    if v == from {
        *v = to.clone();
        return;
    }
    match v {
        Value::Array(items) => items
            .iter_mut()
            .for_each(|i| replace(i, from, to, depth + 1)),
        Value::Object(m) => m.values_mut().for_each(|i| replace(i, from, to, depth + 1)),
        _ => {}
    }
}

/// A condition as JSON (constants as an empty `all` or `any`).
fn cond_value(c: Cond) -> Value {
    match c {
        Cond::Expr(v) => v,
        Cond::True => json!({ "all": [] }),
        Cond::False => json!({ "any": [] }),
    }
}

/// The variables and objects a condition reads.
fn reads_of(c: &Value, out: &mut Vec<String>, depth: usize) {
    if depth > 2 * conditions::MAX_CONDITION_DEPTH {
        return;
    }
    if let Some(cmp) = c.get("compare") {
        out.extend(
            cmp.get("variable")
                .and_then(Value::as_str)
                .map(str::to_owned),
        );
        out.extend(
            cmp.get("value")
                .and_then(|v| v.get("variable"))
                .and_then(Value::as_str)
                .map(str::to_owned),
        );
    }
    if let Some(o) = c
        .get("object_state")
        .and_then(|o| o.get("object"))
        .and_then(Value::as_str)
    {
        out.push(o.to_owned());
    }
    for k in ["all", "any"] {
        for p in list(c.get(k)) {
            reads_of(p, out, depth + 1);
        }
    }
    if let Some(n) = c.get("not") {
        reads_of(n, out, depth + 1);
    }
}

/// Objects a condition tests for `disabled`.
fn disabled_tests(c: &Value, out: &mut Vec<String>, depth: usize) {
    if depth > 2 * conditions::MAX_CONDITION_DEPTH {
        return;
    }
    if let Some(os) = c.get("object_state")
        && os.get("state").and_then(Value::as_str) == Some("disabled")
        && let Some(o) = os.get("object").and_then(Value::as_str)
    {
        out.push(o.to_owned());
    }
    for k in ["all", "any"] {
        for p in list(c.get(k)) {
            disabled_tests(p, out, depth + 1);
        }
    }
    if let Some(n) = c.get("not") {
        disabled_tests(n, out, depth + 1);
    }
}
