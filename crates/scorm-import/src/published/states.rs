//! States of published objects (M84 Task 5): names, what each state changes (text, picture,
//! fill and outline), the start state, and the states of a `stategroup`.
//!
//! The normal state is the object's own data, so `states[]` entries add the others. Names are
//! `_default` followed by state parts (`_default_Hover_Disabled`); exactly one built-in part
//! maps to our built-in state, any other name becomes a custom state with its parts joined by
//! spaces (spec amendment 5).

use std::collections::{BTreeSet, HashMap};

use serde_json::{Map, Value, json};

use super::course::{Build, GroupCx};
use super::objects;
use super::shapes;
use super::text;
use super::timeline::list;

/// Most states kept on one object (the course limit).
const MAX_STATES: usize = coursecraft_course::MAX_STATES_PER_OBJECT;
/// Most `states[]` entries read from one object.
const MAX_STATE_ENTRIES: usize = 128;
/// Longest state name, in characters (the course limit).
const MAX_STATE_NAME_CHARS: usize = 64;
/// Most visibility rules read from one state group.
const MAX_GROUP_RULES: usize = 256;

/// A published state name read as ours.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StateName {
    /// `_default`: the object's own look.
    Normal,
    /// A built-in (`hover`, `down`, `selected`, `visited`, `disabled`) or a custom name.
    Named(String),
    /// Nothing usable (empty, or a name our model reserves).
    Skip,
}

/// Our name for the published state `name` (amendment 5).
pub(crate) fn state_name(name: &str) -> StateName {
    let name = name.trim();
    let rest = match name.strip_prefix("_default") {
        Some(r) => r,
        None => return named(name),
    };
    let parts: Vec<&str> = rest.split('_').filter(|p| !p.trim().is_empty()).collect();
    match parts.as_slice() {
        [] => StateName::Normal,
        [one] => match builtin(one) {
            Some(b) => StateName::Named(b.to_owned()),
            None => named(one),
        },
        many => named(&many.join(" ")),
    }
}

fn builtin(part: &str) -> Option<&'static str> {
    ["hover", "down", "selected", "visited", "disabled"]
        .into_iter()
        .find(|b| part.trim().eq_ignore_ascii_case(b))
}

fn named(s: &str) -> StateName {
    let s: String = s.trim().chars().take(MAX_STATE_NAME_CHARS).collect();
    let s = s.trim().to_owned();
    if s.is_empty() || s.eq_ignore_ascii_case("normal") || s.eq_ignore_ascii_case("hidden") {
        StateName::Skip
    } else {
        StateName::Named(s)
    }
}

/// Whether the object starts disabled (its private `_disabled` variable starts true).
pub(crate) fn starts_disabled(o: &Value) -> bool {
    list(o.get("variables")).iter().any(|v| {
        v.get("name").and_then(Value::as_str) == Some("_disabled")
            && v.get("value").and_then(Value::as_bool) == Some(true)
    })
}

/// The `StateDef`s of the course object `obj` made from the published object `o`: one per
/// usable `states[]` entry, first of each name, at most [`MAX_STATES`]. Each carries what
/// differs from the object: the picture (a picture's own, or a drawing written out as SVG), the
/// fill and outline of a plain drawing, and the text of the matching `textLib` entry. A state
/// that changes nothing is kept too, so triggers and conditions can name it.
pub(crate) fn object_states(
    b: &mut Build<'_, '_>,
    o: &Value,
    obj: &Map<String, Value>,
) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for st in list(o.get("states")).iter().take(MAX_STATE_ENTRIES) {
        let raw = st.get("name").and_then(Value::as_str).unwrap_or("");
        let StateName::Named(name) = state_name(raw) else {
            continue;
        };
        if out.len() >= MAX_STATES {
            b.at.left_out("object states past the limit of 32 per object", 1);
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
        let tokens = raw
            .trim()
            .strip_prefix("_default_")
            .unwrap_or(raw.trim())
            .to_owned();
        overrides(b, o, st, &tokens, obj, &mut def);
        out.push(Value::Object(def));
    }
    out
}

/// What the state entry `st` changes on `obj`, into `def`.
fn overrides(
    b: &mut Build<'_, '_>,
    o: &Value,
    st: &Value,
    tokens: &str,
    obj: &Map<String, Value>,
    def: &mut Map<String, Value>,
) {
    let kind = obj.get("kind");
    let ty = kind.and_then(|k| k.get("type")).and_then(Value::as_str);
    let data = st.get("data");
    let pr = data
        .and_then(|d| d.get("vectorData"))
        .and_then(|v| v.get("pr"));
    match ty {
        Some("image") => {
            let base = kind.and_then(|k| k.get("src")).and_then(Value::as_str);
            if let Some(src) = picture(b, o, data, pr)
                && Some(src.as_str()) != base
            {
                def.insert("src".into(), json!(src));
            }
        }
        Some("shape" | "path") => {
            let Some(node) = shapes::node(b.published.paths.as_ref(), pr) else {
                return;
            };
            let Some(p) = b.shape_cache.plain(pr, node) else {
                return;
            };
            let base_fill = kind.and_then(|k| k.get("fill")).and_then(Value::as_str);
            if let Some(fill) = &p.fill
                && Some(fill.as_str()) != base_fill
            {
                def.insert("fill".into(), json!(fill));
            }
            if let Some((color, width)) = &p.outline
                && *width > 0.0
            {
                let outline = json!({ "color": color, "width": (width * 10.0).round() / 10.0 });
                if kind.and_then(|k| k.get("outline")) != Some(&outline) {
                    def.insert("outline".into(), outline);
                }
            }
        }
        _ => {}
    }
    let base_text = match ty {
        Some("text") => kind.and_then(Value::as_object),
        Some("shape") => kind.and_then(|k| k.get("text")).and_then(Value::as_object),
        _ => None,
    };
    if let Some(base) = base_text {
        state_text(b, o, tokens, base, def);
    }
}

/// The picture a state shows: its `imagedata` asset, or its drawing written out as SVG over the
/// same view as the object's own drawing.
fn picture(
    b: &mut Build<'_, '_>,
    o: &Value,
    data: Option<&Value>,
    pr: Option<&Value>,
) -> Option<String> {
    if let Some(asset) = data
        .and_then(|d| d.get("imagedata"))
        .and_then(|i| i.get("assetId"))
    {
        let jssvg = b
            .asset(asset)
            .and_then(|a| a.get("jsType"))
            .and_then(Value::as_str)
            == Some("jssvg");
        return if jssvg {
            b.svg_asset(asset)
        } else {
            b.keep_asset(asset)
        };
    }
    // A drawing written out as SVG (a picture object has its picture in `imagedata`).
    if o.get("imagelib").is_some() || o.get("kind").and_then(Value::as_str) != Some("vectorshape") {
        return None;
    }
    let node = shapes::node(b.published.paths.as_ref(), pr)?;
    let n = |k: &str| {
        o.get(k)
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
    };
    let html5 = o
        .get("data")
        .and_then(|d| d.get("html5data"))
        .and_then(objects::local_box);
    let (kind, _) = objects::svg_picture(
        b,
        node,
        pr,
        (0.0, 0.0, n("width"), n("height")),
        html5,
        None,
    )?;
    kind.get("src").and_then(Value::as_str).map(str::to_owned)
}

/// The text of the state with parts `tokens`, from the `textLib` entry whose link carries
/// them: `text`, `text_style`, `runs` and `paragraphs` where they differ from `base`.
fn state_text(
    b: &mut Build<'_, '_>,
    o: &Value,
    tokens: &str,
    base: &Map<String, Value>,
    def: &mut Map<String, Value>,
) {
    let oid = o.get("id").and_then(Value::as_str);
    let Some(entry) = list(o.get("textLib")).iter().find(|e| {
        e.get("type").and_then(Value::as_str) != Some("hiddentext")
            && text::entry_state(e, oid) == tokens
    }) else {
        return;
    };
    let Some(t) = text::rich(entry, b.published.paths.as_ref(), &b.vars) else {
        return;
    };
    let mut fields = t.fields(entry, 0.0, 0.0, (0.0, 0.0));
    // The text sits in the object's own box.
    if let Some(Value::Object(style)) = fields.get_mut("style") {
        style.remove("insets");
        if let Some(insets) = base.get("style").and_then(|s| s.get("insets")) {
            style.insert("insets".into(), insets.clone());
        }
    }
    for (from, to) in [
        ("text", "text"),
        ("style", "text_style"),
        ("runs", "runs"),
        ("paragraphs", "paragraphs"),
    ] {
        if let Some(v) = fields.get(from)
            && base.get(from) != Some(v)
        {
            def.insert(to.into(), v.clone());
        }
    }
}

/// A `stategroup`: its members show or hide by the group's state, and an outermost group with
/// only drawable members becomes an interactive group (one button with shared states).
///
/// Storyline shows and hides members in the group's `ActGrpSetStatesFinal` list: an
/// `if_action` per member tests one state flag (`#_hover`, `#_visited`, `#_state` = a name…)
/// and shows the member when it holds. A member shown only in some states is drawn at opacity 0
/// with an opacity override in those states; one shown in the normal state gets opacity 0 in
/// the group's other states.
pub(crate) fn state_group(
    b: &mut Build<'_, '_>,
    g: &GroupCx,
    source: &Value,
    path: &str,
    out: &mut [Value],
    record: &mut Map<String, Value>,
) {
    // The group's states: its `actionstates` and the states its rules test.
    let mut group_states: BTreeSet<String> = list(source.get("actionstates"))
        .iter()
        .filter_map(|s| s.get("name").and_then(Value::as_str))
        .filter_map(|n| match state_name(n) {
            StateName::Named(n) => Some(n),
            _ => None,
        })
        .collect();
    // Published member reference → the states it shows in (`None` is the normal state).
    let mut shows: HashMap<String, BTreeSet<Option<String>>> = HashMap::new();
    let rules = source
        .get("actionGroups")
        .and_then(|a| a.get("ActGrpSetStatesFinal"))
        .map(|g| list(g.get("actions")))
        .unwrap_or_default();
    for rule in rules.iter().take(MAX_GROUP_RULES) {
        if rule.get("kind").and_then(Value::as_str) != Some("if_action") {
            continue;
        }
        let Some(state) = rule
            .get("condition")
            .and_then(|c| c.get("statement"))
            .and_then(tested_state)
        else {
            continue;
        };
        if let Some(s) = &state {
            group_states.insert(s.clone());
        }
        for a in list(rule.get("thenActions")) {
            if a.get("kind").and_then(Value::as_str) == Some("show")
                && let Some(r) = super::timeline::object_ref(a)
            {
                shows.entry(r.to_owned()).or_default().insert(state.clone());
            }
        }
    }
    let prefix = format!("{path}.");
    let mut dropped = 0usize;
    for (reference, visible) in &shows {
        let last = reference.rsplit('.').next().unwrap_or(reference);
        let member = format!("{prefix}{last}");
        let ids: Vec<String> = out
            .iter()
            .filter_map(|o| o.get("id").and_then(Value::as_str))
            .filter(|id| b.at.sources.get(*id).is_some_and(|p| *p == member))
            .map(str::to_owned)
            .collect();
        for obj in out.iter_mut() {
            let hit = obj
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| ids.iter().any(|i| i == id));
            if let (true, Value::Object(m)) = (hit, obj) {
                dropped += show_in(m, visible, &group_states);
            }
        }
    }
    b.at.left_out(
        "state group visibility changes past the limit of 32 states per object",
        dropped,
    );
    let outermost = g.course_group.as_deref() == Some(g.id.as_str());
    let drawable = |o: &Value| {
        matches!(
            o.get("kind")
                .and_then(|k| k.get("type"))
                .and_then(Value::as_str),
            Some("shape" | "text" | "image" | "path" | "button")
        )
    };
    let members: Vec<&Value> = out
        .iter()
        .filter(|o| o.get("group").and_then(Value::as_str) == Some(g.id.as_str()))
        .collect();
    if !outermost || members.is_empty() {
        return;
    }
    if !members
        .iter()
        .all(|o| drawable(o) && o.get("panel").is_none())
    {
        b.at.left_out(
            "button behaviours of state groups holding media or scroll areas",
            1,
        );
        return;
    }
    record.insert("interactive".into(), json!(true));
    if starts_disabled(source) {
        record.insert("initial_state".into(), json!("disabled"));
    }
    // The shared state starts hidden when the members would (a trigger shows the group).
    let hidden = members
        .iter()
        .all(|o| o.get("initial_state").and_then(Value::as_str) == Some("hidden"));
    for obj in out.iter_mut() {
        if obj.get("group").and_then(Value::as_str) == Some(g.id.as_str())
            && let Value::Object(m) = obj
        {
            m.remove("initial_state");
        }
    }
    if hidden {
        record.insert("initial_state".into(), json!("hidden"));
    }
}

/// The state a visibility rule tests: `Some(None)` for the normal state, `Some(Some(name))` for
/// another, `None` when the test is not a single state flag.
fn tested_state(statement: &Value) -> Option<Option<String>> {
    let parts: Vec<&Value> = match statement.get("kind").and_then(Value::as_str) {
        Some("and") => list(statement.get("statements")).iter().collect(),
        Some("compare") => vec![statement],
        _ => return None,
    };
    let mut found = None;
    for p in parts {
        let a = p.get("valuea").and_then(Value::as_str).unwrap_or("");
        if a.ends_with(".$OnStage") {
            continue;
        }
        if p.get("operator").and_then(Value::as_str) != Some("eq") || found.is_some() {
            return None;
        }
        let vb = p.get("valueb");
        let state = match a {
            "#_state" | "#_stateName" => match state_name(vb.and_then(Value::as_str)?) {
                StateName::Normal => None,
                StateName::Named(n) => Some(n),
                StateName::Skip => return None,
            },
            flag => {
                if vb.and_then(Value::as_bool) != Some(true) {
                    return None;
                }
                Some(match flag {
                    "#_hover" => "hover".to_owned(),
                    "#_down" => "down".to_owned(),
                    "#_visited" => "visited".to_owned(),
                    "#_selected" => "selected".to_owned(),
                    "#_disabled" => "disabled".to_owned(),
                    "#_review" => "Review".to_owned(),
                    "#_dropcorrect" => "Drop Correct".to_owned(),
                    "#_dropincorrect" => "Drop Incorrect".to_owned(),
                    _ => return None,
                })
            }
        };
        found = Some(state);
    }
    found
}

/// Make the member `m` visible only in the states `visible` (`None` is normal) of a group with
/// the states `all`. Gives how many overrides did not fit under the state limit.
fn show_in(
    m: &mut Map<String, Value>,
    visible: &BTreeSet<Option<String>>,
    all: &BTreeSet<String>,
) -> usize {
    let own = m.get("opacity").and_then(Value::as_f64).unwrap_or(1.0);
    let mut dropped = 0;
    if visible.contains(&None) {
        for s in all
            .iter()
            .filter(|s| !visible.contains(&Some((*s).clone())))
        {
            dropped += usize::from(!set_opacity(m, s, 0.0));
        }
    } else {
        m.insert("opacity".into(), json!(0.0));
        for s in visible.iter().flatten() {
            dropped += usize::from(!set_opacity(m, s, own));
        }
    }
    dropped
}

/// Set `opacity` in the state `name` of `m`, adding the state when it is missing (within the
/// state limit). `false` when it did not fit.
fn set_opacity(m: &mut Map<String, Value>, name: &str, opacity: f64) -> bool {
    let states = m
        .entry("states")
        .or_insert_with(|| Value::Array(Vec::new()));
    let Value::Array(list) = states else {
        return false;
    };
    if let Some(Value::Object(def)) = list
        .iter_mut()
        .find(|s| s.get("name").and_then(Value::as_str) == Some(name))
    {
        def.insert("opacity".into(), json!(opacity));
        return true;
    }
    if list.len() < MAX_STATES {
        list.push(json!({ "name": name, "opacity": opacity }));
        return true;
    }
    false
}
