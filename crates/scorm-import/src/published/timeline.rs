//! Timeline of a published layer (M78 Task 5): start and end times from `show` and `hide`
//! ticks, hidden starts, entrance and exit animations, and the group records that carry a
//! group's animation or its button behaviour. States come from [`super::states`].
//!
//! Rules (spec amendments 3 and 4):
//! - A `show` tick gives the start time of the object it names, a `hide` tick its end time. An
//!   object with no tick of its own takes the tick of the nearest group above it.
//! - An object that no tick shows starts `hidden` when some trigger shows it
//!   ([`trigger_shown`]); otherwise it is visible from 0. Zero-size helpers were already left
//!   out by the object walk.
//! - The data names no effect, so the effect is read from what the tweens change
//!   ([`animation`]).

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

use super::course::{Build, GroupCx};
use super::limits::MAX_ACTION_DEPTH;
use super::states;

/// Most timeline actions read from one layer.
const MAX_TICK_ACTIONS: usize = 100_000;
/// Most actions visited by one [`trigger_shown`] scan.
const MAX_SCAN_ACTIONS: usize = 200_000;
/// Deepest object nesting indexed in a layer.
const MAX_TREE_DEPTH: usize = 32;
/// Most objects indexed in a layer.
const MAX_TREE_OBJECTS: usize = 20_000;
/// Most animations read from one object.
const MAX_ANIMATIONS: usize = 64;
/// Most tweens read from one animation.
const MAX_TWEENS: usize = 16;
/// Longest time kept, in milliseconds (the course limit).
const MAX_MS: f64 = coursecraft_course::MAX_TIMELINE_DURATION_MS as f64;
/// An animation with no usable length.
const DEFAULT_ANIMATION_MS: u32 = 500;

/// What the timeline ticks of a layer say about one object reference.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Life {
    /// When a `show` tick shows it, and the animation id of a `custom` show.
    pub(crate) show: Option<(u32, Option<String>)>,
    /// When a `hide` tick hides it, and the animation id of a `custom` hide.
    pub(crate) hide: Option<(u32, Option<String>)>,
}

/// The `show` and `hide` ticks of `layer`, keyed by object reference (`objRef.value`), whole and
/// as its last dotted part. The earliest show wins, and the earliest hide at or after it.
pub(crate) fn ticks(layer: &Value) -> HashMap<String, Life> {
    let mut shows: HashMap<String, (u32, Option<String>)> = HashMap::new();
    let mut hides: HashMap<String, Vec<(u32, Option<String>)>> = HashMap::new();
    let mut read = 0usize;
    for e in list(layer.get("timeline").and_then(|t| t.get("events")))
        .iter()
        .filter(|e| kind(e) == Some("ontimelinetick"))
    {
        let time = e
            .get("time")
            .and_then(number)
            .map_or(0, |t| t.clamp(0.0, MAX_MS).round() as u32);
        for a in list(e.get("actions")) {
            read += 1;
            if read > MAX_TICK_ACTIONS {
                break;
            }
            let k = kind(a);
            if !matches!(k, Some("show" | "hide")) {
                continue;
            }
            let Some(target) = object_ref(a) else {
                continue;
            };
            let anim = (a.get("transition").and_then(Value::as_str) == Some("custom"))
                .then(|| a.get("animationId").and_then(Value::as_str))
                .flatten()
                .map(str::to_owned);
            for key in keys(target) {
                if k == Some("show") {
                    let slot = shows.entry(key).or_insert((time, anim.clone()));
                    if time < slot.0 {
                        *slot = (time, anim.clone());
                    }
                } else {
                    hides.entry(key).or_default().push((time, anim.clone()));
                }
            }
        }
    }
    let mut out: HashMap<String, Life> = HashMap::new();
    for (key, show) in shows {
        out.entry(key).or_default().show = Some(show);
    }
    for (key, mut list) in hides {
        list.sort_by_key(|h| h.0);
        let life = out.entry(key).or_default();
        // Hidden by a tick but never shown by one: on stage from 0 until the hide.
        life.show.get_or_insert((0, None));
        let from = life.show.as_ref().map_or(0, |s| s.0);
        life.hide = list.into_iter().find(|h| h.0 >= from);
    }
    out
}

/// Object references that some trigger of the slide `file` shows: every `show` action outside
/// the layers' timeline ticks, in the slide's, layers' and objects' `events[]` and in their
/// `actionGroups`, through `if_action` branches and `foreach` bodies. References are kept whole
/// and as their last dotted part.
///
/// Every action group is read (so a group reached by `exe_actiongroup` counts once, with no
/// expansion and so no cycles), except the state machinery of state-bearing objects
/// ([`is_state_machinery`]): the objects it shows and hides are mapped to states instead.
/// Nesting is read to [`MAX_ACTION_DEPTH`] and at most [`MAX_SCAN_ACTIONS`] actions.
pub(crate) fn trigger_shown(file: &Value) -> HashSet<String> {
    let mut scan = Scan::default();
    scan.holder(file, 0);
    for layer in list(file.get("slideLayers")) {
        scan.holder(layer, 0);
    }
    scan.out
}

/// Action groups that run hover, press, visited and other built-in states: `ActGrp…`,
/// `_setstates` and `_show`.
pub(crate) fn is_state_machinery(name: &str) -> bool {
    let last = name.rsplit('.').next().unwrap_or(name);
    last.starts_with("ActGrp") || matches!(last, "_setstates" | "_show")
}

#[derive(Default)]
struct Scan {
    out: HashSet<String>,
    seen: usize,
}

impl Scan {
    /// A slide, layer or object: its events, its action groups and the objects inside it.
    fn holder(&mut self, v: &Value, depth: usize) {
        if depth > MAX_TREE_DEPTH || self.seen > MAX_SCAN_ACTIONS {
            return;
        }
        for e in list(v.get("events")) {
            self.actions(list(e.get("actions")), 0);
        }
        if let Some(groups) = v.get("actionGroups").and_then(Value::as_object) {
            for (name, g) in groups {
                if !is_state_machinery(name) {
                    self.actions(list(g.get("actions")), 0);
                }
            }
        }
        for o in list(v.get("objects")) {
            self.holder(o, depth + 1);
        }
        for a in list(v.get("audiolib")) {
            self.holder(a, depth + 1);
        }
    }

    fn actions(&mut self, actions: &[Value], depth: usize) {
        if depth > MAX_ACTION_DEPTH {
            return;
        }
        for a in actions {
            self.seen += 1;
            if self.seen > MAX_SCAN_ACTIONS {
                return;
            }
            match kind(a) {
                Some("show") => {
                    if let Some(target) = object_ref(a) {
                        self.out.extend(keys(target));
                    }
                }
                Some("if_action") => {
                    self.actions(list(a.get("thenActions")), depth + 1);
                    self.actions(list(a.get("elseActions")), depth + 1);
                }
                Some("foreach") => self.actions(list(a.get("actions")), depth + 1),
                _ => {}
            }
        }
    }
}

/// The published objects of a layer by dotted path (`<group>.<child>`, a bare id at the top).
pub(crate) fn tree(layer: &Value) -> HashMap<String, &Value> {
    fn walk<'l>(list: &'l [Value], path: &str, depth: usize, out: &mut HashMap<String, &'l Value>) {
        if depth > MAX_TREE_DEPTH {
            return;
        }
        for o in list {
            if out.len() >= MAX_TREE_OBJECTS {
                return;
            }
            let Some(id) = o
                .get("id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            else {
                // A group with no id (a `shufflegroup`): its children keep the path above.
                walk(self::list(o.get("objects")), path, depth + 1, out);
                continue;
            };
            let here = if path.is_empty() {
                id.to_owned()
            } else {
                format!("{path}.{id}")
            };
            walk(self::list(o.get("objects")), &here, depth + 1, out);
            out.entry(here).or_insert(o);
        }
    }
    let mut out = HashMap::new();
    walk(list(layer.get("objects")), "", 0, &mut out);
    out
}

/// The tick life of the object at dotted `path`: its own (by the whole path, then its last
/// part), else the nearest group's above it. The second item is that group's dotted path, or
/// `None` when the life is the object's own.
fn life_of<'t, 'p>(
    ticks: &'t HashMap<String, Life>,
    path: &'p str,
) -> Option<(&'t Life, Option<&'p str>)> {
    let own = |p: &str| {
        ticks
            .get(p)
            .or_else(|| p.rsplit('.').next().and_then(|last| ticks.get(last)))
            .filter(|l| l.show.is_some())
    };
    if let Some(l) = own(path) {
        return Some((l, None));
    }
    let mut p = path;
    while let Some((up, _)) = p.rsplit_once('.') {
        if let Some(l) = own(up) {
            return Some((l, Some(up)));
        }
        p = up;
    }
    None
}

/// Whether a trigger shows the object at `path` or a group above it.
fn shown_by_trigger(shown: &HashSet<String>, path: &str) -> bool {
    let hit =
        |p: &str| shown.contains(p) || p.rsplit('.').next().is_some_and(|l| shown.contains(l));
    if hit(path) {
        return true;
    }
    let mut p = path;
    while let Some((up, _)) = p.rsplit_once('.') {
        if hit(up) {
            return true;
        }
        p = up;
    }
    false
}

/// Apply timing, hidden starts, animations and states to the objects `out` of `layer`, and
/// build the group records of the groups read from `groups_from` on (into
/// `b.at.group_records`). Called by the object walk before its final check.
pub(crate) fn apply(b: &mut Build<'_, '_>, layer: &Value, out: &mut [Value], groups_from: usize) {
    let ticks = ticks(layer);
    let tree = tree(layer);
    let mut motion_paths = 0usize;
    let mut unmatched = 0usize;
    let mut counted: HashSet<String> = HashSet::new();
    for obj in out.iter_mut() {
        let Some(id) = obj.get("id").and_then(Value::as_str).map(str::to_owned) else {
            continue;
        };
        let Some(path) = b.at.sources.get(&id).cloned() else {
            continue;
        };
        let source = tree.get(&path).copied();
        let Value::Object(m) = obj else {
            continue;
        };
        match life_of(&ticks, &path) {
            Some((life, owner)) => {
                let own = owner.is_none();
                // The exit of whoever owns the tick: the object's own, or its group's (played
                // by the group record or by the members), which ends the object too.
                let holder = match owner {
                    None => source,
                    Some(up) => tree.get(up).copied(),
                };
                let tick_exit = match (&life.hide, holder) {
                    (Some((_, Some(anim))), Some(o)) => {
                        find_animation(o, anim).map(|a| animation(a, Role::Exit))
                    }
                    _ => None,
                };
                if !m.contains_key("timing")
                    && let Some(t) = timing(life, tick_exit.as_ref())
                {
                    m.insert("timing".into(), t);
                }
                let exit = tick_exit.filter(|_| own);
                if own
                    && let (Some((_, Some(anim))), Some(o)) = (&life.show, source)
                    && let Some(a) = find_animation(o, anim)
                {
                    let made = animation(a, Role::Entrance);
                    unmatched += usize::from(made.unmatched);
                    m.insert("entrance".into(), made.value);
                }
                if let Some(e) = exit {
                    unmatched += usize::from(e.unmatched);
                    m.insert("exit".into(), e.value);
                }
            }
            None => {
                if shown_by_trigger(&b.at.trigger_shown, &path) {
                    m.insert("initial_state".into(), json!("hidden"));
                }
            }
        }
        if let Some(o) = source {
            if counted.insert(path.clone()) {
                motion_paths += count_motion_paths(o);
            }
            let mut defs = states::object_states(b, o, m);
            // A start state must be defined on the object.
            if !m.contains_key("initial_state") && states::starts_disabled(o) {
                if !defs
                    .iter()
                    .any(|d| d.get("name") == Some(&json!("disabled")))
                {
                    defs.push(json!({ "name": "disabled" }));
                }
                m.insert("initial_state".into(), json!("disabled"));
            }
            if !defs.is_empty() {
                m.insert("states".into(), Value::Array(defs));
            }
        }
    }
    let groups: Vec<GroupCx> = b.at.groups.get(groups_from..).unwrap_or_default().to_vec();
    for g in &groups {
        let Some(path) = b.at.sources.get(&g.id).cloned() else {
            continue;
        };
        let Some(source) = tree.get(&path).copied() else {
            continue;
        };
        if counted.insert(path.clone()) {
            motion_paths += count_motion_paths(source);
        }
        let mut record = Map::new();
        if let Some((life, None)) = life_of(&ticks, &path) {
            for (slot, role, field) in [
                (&life.show, Role::Entrance, "entrance"),
                (&life.hide, Role::Exit, "exit"),
            ] {
                let Some((_, Some(anim))) = slot else {
                    continue;
                };
                let Some(a) = find_animation(source, anim) else {
                    continue;
                };
                let made = animation(a, role);
                unmatched += usize::from(made.unmatched);
                if g.course_group.as_deref() == Some(g.id.as_str()) {
                    record.insert(field.into(), made.value);
                } else {
                    // No record of its own: the members play it, unless they have their own.
                    let prefix = format!("{path}.");
                    for obj in out.iter_mut() {
                        let inside = obj
                            .get("id")
                            .and_then(Value::as_str)
                            .and_then(|id| b.at.sources.get(id))
                            .is_some_and(|p| p.starts_with(&prefix));
                        if inside
                            && let Value::Object(m) = obj
                            && !m.contains_key(field)
                        {
                            m.insert(field.into(), made.value.clone());
                        }
                    }
                }
            }
        }
        if g.kind == "stategroup" {
            states::state_group(b, g, source, &path, out, &mut record);
        }
        if !record.is_empty() && g.course_group.as_deref() == Some(g.id.as_str()) {
            record.insert("id".into(), json!(g.id));
            b.at.group_records.push(Value::Object(record));
        }
    }
    b.at.left_out("motion paths", motion_paths);
    b.at.left_out(
        "entrance and exit effects CourseCraft has no match for (played as a fade)",
        unmatched,
    );
}

/// `timing` from a tick life: the start of its show, and the end of its hide (after the exit
/// animation, which starts at the hide). `None` when it starts at 0 and has no end.
fn timing(life: &Life, exit: Option<&Made>) -> Option<Value> {
    let start = life.show.as_ref().map_or(0, |s| s.0);
    let mut t = Map::new();
    if start > 0 {
        t.insert("start_ms".into(), json!(start));
    }
    if let Some((hide, _)) = &life.hide {
        let extra = exit
            .and_then(|e| e.value.get("duration_ms"))
            .and_then(Value::as_u64)
            .unwrap_or(0) as u32;
        let end = hide
            .saturating_add(extra)
            .min(coursecraft_course::MAX_TIMELINE_DURATION_MS);
        if end > start {
            t.insert("end_ms".into(), json!(end));
        }
    }
    (!t.is_empty()).then(|| {
        t.entry("start_ms").or_insert(json!(0));
        Value::Object(t)
    })
}

/// The object's `animations[]` entry with id `id`.
fn find_animation<'o>(o: &'o Value, id: &str) -> Option<&'o Value> {
    list(o.get("animations"))
        .iter()
        .take(MAX_ANIMATIONS)
        .find(|a| a.get("id").and_then(Value::as_str) == Some(id))
}

/// Motion paths of an object: animations with a generated id that move it, and entrances or
/// exits that move it along an absolute path when no generated one does.
pub(crate) fn count_motion_paths(o: &Value) -> usize {
    let anims = list(o.get("animations"));
    let generated = anims
        .iter()
        .take(MAX_ANIMATIONS)
        .filter(|a| {
            !matches!(
                a.get("id").and_then(Value::as_str),
                Some("Entrance" | "Exit")
            ) && tweens(a).any(|t| t.get("position").is_some())
        })
        .count();
    if generated > 0 {
        return generated;
    }
    anims
        .iter()
        .take(MAX_ANIMATIONS)
        .filter(|a| {
            tweens(a).any(|t| {
                t.get("position")
                    .is_some_and(|p| relative_offset(p, Role::Entrance).is_none())
            })
        })
        .count()
}

/// Whether an animation brings the object in or takes it out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Entrance,
    Exit,
}

/// An animation as course JSON (`{effect, duration_ms, easing}`); `unmatched` when nothing in
/// its tweens has a match and it plays as a fade.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Made {
    pub(crate) value: Value,
    pub(crate) unmatched: bool,
}

/// The course animation for the published `animation` entry, read from what its tweens change
/// (amendment 4): a mask by its type (wipe, split, box, circle); a relative move: fly in or out
/// from the side it comes from or goes to; rotation with scale: spin and grow; rotation: spin;
/// scale: grow; alpha alone: fade. Anything else is a fade, marked `unmatched`. A move along an
/// absolute path is a motion path ([`count_motion_paths`]) and does not decide the effect.
pub(crate) fn animation(anim: &Value, role: Role) -> Made {
    let ts: Vec<&Value> = tweens(anim).collect();
    let part = |k: &str| ts.iter().find_map(|t| t.get(k).filter(|v| v.is_object()));
    let mask = part("mask");
    let moves = ts
        .iter()
        .filter_map(|t| t.get("position"))
        .find_map(|p| relative_offset(p, role).map(|o| (p, o)));
    let rotation = part("rotation");
    let scale = part("scale");
    let alpha = part("alpha");
    let mut unmatched = false;
    let (effect, lead) = if let Some(m) = mask
        && let Some(e) = mask_effect(m, role)
    {
        (e, Some(m))
    } else if let Some((p, (dx, dy))) = moves {
        (json!({ "type": "fly_in", "from": side(dx, dy) }), Some(p))
    } else if let Some(r) = rotation {
        let id = if scale.is_some() { "spin_grow" } else { "spin" };
        (json!({ "type": id, "turn": turn(r) }), Some(r))
    } else if let Some(s) = scale {
        (json!({ "type": "grow" }), Some(s))
    } else if let Some(a) = alpha
        && mask.is_none()
    {
        (json!({ "type": "fade" }), Some(a))
    } else {
        unmatched = !ts.is_empty() || mask.is_some();
        (json!({ "type": "fade" }), alpha)
    };
    let duration = anim
        .get("duration")
        .and_then(number)
        .or_else(|| {
            ts.iter()
                .filter_map(|t| t.get("duration").and_then(number))
                .reduce(f64::max)
        })
        .filter(|d| *d >= 1.0)
        .map_or(DEFAULT_ANIMATION_MS, |d| d.round().min(60_000.0) as u32);
    let mut v = json!({ "effect": effect, "duration_ms": duration });
    v["easing"] = json!(easing(lead));
    Made {
        value: v,
        unmatched,
    }
}

/// A mask tween as one of our effects: `wipe` with its side, `split`, or `shape` (box, circle,
/// diamond, plus). `None` for other mask types. Our exits play the effect backwards, so an
/// exit's side and in/out are turned round: a Storyline wipe-out from the left takes the object
/// away starting at the left, which is our wipe from the right played backwards.
fn mask_effect(m: &Value, role: Role) -> Option<Value> {
    let exit = role == Role::Exit;
    let dir = list(m.get("settings"))
        .iter()
        .find(|s| s.get("name").and_then(Value::as_str) == Some("direction"))
        .and_then(|s| s.get("value"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    let inout = match (dir.ends_with("in"), exit) {
        (true, false) | (false, true) => "in",
        _ => "out",
    };
    match m.get("type").and_then(Value::as_str)? {
        "wipe" => {
            let from = match (dir.as_str(), exit) {
                ("fromright", false) => "right",
                ("fromtop", false) | ("frombottom", true) => "top",
                ("frombottom", false) | ("fromtop", true) => "bottom",
                ("fromright", true) => "left",
                (_, true) => "right",
                _ => "left",
            };
            Some(json!({ "type": "wipe", "from": from }))
        }
        "split" => {
            let orientation = if dir.starts_with("horizontal") {
                "horizontal"
            } else {
                "vertical"
            };
            Some(json!({ "type": "split", "orientation": orientation, "inout": inout }))
        }
        shape @ ("box" | "circle" | "diamond" | "plus") => {
            Some(json!({ "type": "shape", "shape": shape, "inout": inout }))
        }
        _ => None,
    }
}

/// The offset `(dx, dy)` of a relative move (anchors at `$RawXPos`/`$RawYPos` plus offsets):
/// where an entrance starts from, or where an exit ends, relative to the object's place.
/// `None` for an absolute path (a motion path) or no move.
fn relative_offset(p: &Value, role: Role) -> Option<(f64, f64)> {
    let seg = list(p.get("path")).first()?;
    let (a, b) = (seg.get("anchora")?, seg.get("anchorb")?);
    let relative = |v: &Value| {
        ["x", "y"].iter().all(|k| {
            v.get(k)
                .and_then(Value::as_str)
                .is_some_and(|s| s.starts_with('$'))
        })
    };
    if !relative(a) || !relative(b) {
        return None;
    }
    let d = |v: &Value, k: &str| v.get(k).and_then(number).unwrap_or(0.0);
    let (ax, ay, bx, by) = (d(a, "dx"), d(a, "dy"), d(b, "dx"), d(b, "dy"));
    let (dx, dy) = match role {
        Role::Entrance => (ax - bx, ay - by),
        Role::Exit => (bx - ax, by - ay),
    };
    (dx.abs() + dy.abs() > 0.5).then_some((dx, dy))
}

/// The side or corner an offset points to (y grows down). For an entrance it is where the object
/// comes from; for an exit, where it goes.
fn side(dx: f64, dy: f64) -> &'static str {
    let (h, v) = (dx.abs(), dy.abs());
    if h > 2.0 * v {
        if dx < 0.0 { "left" } else { "right" }
    } else if v > 2.0 * h {
        if dy < 0.0 { "top" } else { "bottom" }
    } else {
        match (dx < 0.0, dy < 0.0) {
            (true, true) => "top_left",
            (false, true) => "top_right",
            (true, false) => "bottom_left",
            (false, false) => "bottom_right",
        }
    }
}

/// How far a rotation tween turns, in degrees: its largest numeric value, else a whole turn.
fn turn(r: &Value) -> u32 {
    let seg = list(r.get("path")).first();
    let most = ["dend", "dstart", "end", "start"]
        .iter()
        .filter_map(|k| seg.and_then(|s| s.get(*k)).and_then(number))
        .map(f64::abs)
        .fold(0.0, f64::max);
    if most >= 1.0 {
        most.round().min(3600.0) as u32
    } else {
        360
    }
}

/// Our easing for a tween part's `easing` and `easingdir`.
fn easing(part: Option<&Value>) -> &'static str {
    let get = |k: &str| part.and_then(|p| p.get(k)).and_then(Value::as_str);
    match (get("easing"), get("easingdir")) {
        (Some("linear"), _) => "linear",
        (_, Some("easein")) => "ease_in",
        (_, Some("easeinout")) => "ease_in_out",
        _ => "ease_out",
    }
}

fn tweens(anim: &Value) -> impl Iterator<Item = &Value> {
    list(anim.get("tweens")).iter().take(MAX_TWEENS)
}

/// A number given as a JSON number or as text.
pub(crate) fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
    .filter(|n| n.is_finite())
}

/// An action's `objRef.value`.
pub(crate) fn object_ref(a: &Value) -> Option<&str> {
    a.get("objRef")?
        .get("value")?
        .as_str()
        .filter(|s| !s.is_empty())
}

/// A reference whole, and its last dotted part.
fn keys(r: &str) -> Vec<String> {
    let mut out = vec![r.to_owned()];
    if let Some((_, last)) = r.rsplit_once('.')
        && !last.is_empty()
    {
        out.push(last.to_owned());
    }
    out
}

fn kind(v: &Value) -> Option<&str> {
    v.get("kind").and_then(Value::as_str)
}

pub(crate) fn list(v: Option<&Value>) -> &[Value] {
    v.and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}
