//! Triggers of published slides (M84 Task 6): events, actions, action groups, conditions, the
//! machinery left out and the limits. Every package is built by the test code; nothing comes
//! from a sample.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::{Value, json};

use super::limits::{MAX_ACTION_DEPTH, MAX_TRIGGERS_PER_SLIDE};
use super::tests_course::{course_json, data, encode, file, import, notes, rec, scene};
use super::tests_objects::{rect_node, shape, with};
use crate::Imported;

/// Import `files` (slide files, in one scene) with author `vars`, `assets` and `extra` files.
fn pkg(files: &[Value], vars: Value, assets: Value, extra: Vec<(&str, Vec<u8>)>) -> Imported {
    let recs = files
        .iter()
        .map(|f| rec(f["id"].as_str().unwrap(), "T"))
        .collect();
    let mut d = data(vec![scene("6SceneAbcde", "Scene1", recs)]);
    d["variables"] = vars;
    d["assetLib"] = assets;
    let lib = json!({ "commandset-1": rect_node("#FF0000") });
    let mut all: Vec<(&str, Vec<u8>)> = vec![(
        "html5/data/js/paths.js",
        encode("paths", &json!({ "Lib": lib, "common": {} })),
    )];
    all.extend(extra);
    let i = import(&d, files, &all);
    assert!(
        notes(&i)[0].starts_with("Rebuilt from a package published from Storyline"),
        "fell back: {:#?}",
        notes(&i)
    );
    i
}

fn one(f: Value) -> Imported {
    pkg(&[f], json!([]), json!([]), vec![])
}

/// A slide file `id` whose base layer holds `objects`, with the slide's own `events`.
fn slide(id: &str, objects: Vec<Value>, events: Value) -> Value {
    let mut f = file(id);
    f["slideLayers"][0]["objects"] = Value::Array(objects);
    f["events"] = events;
    f
}

fn ev(kind: &str, actions: Value) -> Value {
    json!({ "kind": kind, "actions": actions })
}

fn r(v: &str) -> Value {
    json!({ "type": "string", "value": v })
}

fn act(kind: &str, target: &str) -> Value {
    json!({ "kind": kind, "objRef": r(target) })
}

fn show(target: &str) -> Value {
    json!({ "kind": "show", "transition": "appear", "objRef": r(target) })
}

fn hide(target: &str) -> Value {
    json!({ "kind": "hide", "transition": "appear", "objRef": r(target) })
}

fn group_call(id: &str) -> Value {
    json!({ "kind": "exe_actiongroup", "id": id, "scopeRef": r("_this") })
}

fn adjust(var: &str, op: &str, value: Value) -> Value {
    json!({ "kind": "adjustvar", "variable": var, "operator": op, "value": value })
}

fn compare(a: &str, ta: &str, op: &str, b: Value, tb: &str) -> Value {
    json!({ "kind": "compare", "operator": op, "valuea": a, "typea": ta, "valueb": b, "typeb": tb })
}

fn if_action(statement: Value, then: Value, other: Value) -> Value {
    json!({ "kind": "if_action", "condition": { "statement": statement },
            "thenActions": then, "elseActions": other })
}

/// A clickable shape `id` with `events`.
fn button(id: &str, y: i64, events: Value) -> Value {
    with(shape(id, (0, y, 100, 40), 1), "events", events)
}

/// A shape `id` with the published states `states` (`_default_Visited`, …).
fn with_states(o: Value, states: &[&str]) -> Value {
    let list: Vec<Value> = states
        .iter()
        .map(|s| json!({ "kind": "state", "name": s, "data": {} }))
        .collect();
    with(o, "states", Value::Array(list))
}

fn slide_json(i: &Imported, n: usize) -> Value {
    course_json(i)["scenes"][0]["slides"][n].clone()
}

fn triggers(i: &Imported) -> Vec<Value> {
    slide_json(i, 0)["triggers"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

fn has_note(i: &Imported, text: &str) -> bool {
    notes(i).iter().any(|n| n.contains(text))
}

#[test]
fn object_events_map_to_clicks_and_hovers() {
    let b = button(
        "6ButtonAbcd",
        0,
        json!([
            ev("onrelease", json!([show("6TargetAbcd")])),
            ev("onrollover", json!([show("6TargetAbcd")])),
            ev("onrollout", json!([hide("6TargetAbcd")])),
        ]),
    );
    let t = shape("6TargetAbcd", (0, 100, 100, 40), 1);
    let i = one(slide("a1", vec![b, t], json!([])));
    let ts = triggers(&i);
    let whens: Vec<&Value> = ts.iter().map(|t| &t["when"]).collect();
    assert_eq!(
        whens,
        [
            &json!({ "event": "click", "object": "6ButtonAbcd" }),
            &json!({ "event": "hover_start", "object": "6ButtonAbcd" }),
            &json!({ "event": "hover_end", "object": "6ButtonAbcd" }),
        ]
    );
    assert_eq!(
        ts[0]["action"],
        json!({ "action": "change_state", "object": "6TargetAbcd", "state": "normal" })
    );
    assert_eq!(
        ts[2]["action"],
        json!({ "action": "change_state", "object": "6TargetAbcd", "state": "hidden" })
    );
    // A trigger shows it, so it starts hidden.
    let objs = slide_json(&i, 0)["objects"].clone();
    let target = objs
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == "6TargetAbcd")
        .unwrap();
    assert_eq!(target["initial_state"], "hidden");
}

#[test]
fn slide_events_live_on_the_slide_itself() {
    let vars = json!([{ "name": "Seen", "type": "number", "value": 0 }]);
    let events = json!([
        ev(
            "onslidestart",
            json!([adjust(
                "_player.Seen",
                "add",
                json!({ "type": "number", "value": 1 })
            )])
        ),
        ev(
            "ontransitionin",
            json!([adjust(
                "_player.Seen",
                "add",
                json!({ "type": "number", "value": 2 })
            )])
        ),
        ev(
            "ontimelinecomplete",
            json!([adjust(
                "_player.Seen",
                "set",
                json!({ "type": "number", "value": 9 })
            )])
        ),
        ev(
            "onsubmitslide",
            json!([adjust(
                "Seen",
                "sub",
                json!({ "type": "number", "value": 1 })
            )])
        ),
        ev("onnextslide", json!([act("gotoplay", "_parent.a1")])),
        ev(
            "onbeforeslidein",
            json!([adjust(
                "Seen",
                "set",
                json!({ "type": "number", "value": 5 })
            )])
        ),
    ]);
    let i = pkg(&[slide("a1", vec![], events)], vars, json!([]), vec![]);
    let ts = triggers(&i);
    let got: Vec<(Value, Value)> = ts
        .iter()
        .map(|t| (t["when"].clone(), t["action"]["op"].clone()))
        .collect();
    assert_eq!(
        got,
        [
            (json!({ "event": "timeline_starts" }), json!("add")),
            (json!({ "event": "timeline_starts" }), json!("add")),
            (json!({ "event": "timeline_ends" }), json!("assign")),
            (json!({ "event": "submit" }), json!("subtract")),
        ]
    );
    assert_eq!(
        ts[0]["action"],
        json!({ "action": "set_variable", "variable": "Seen", "op": "add", "value": 1.0 })
    );
    assert!(has_note(
        &i,
        "Left out: 1 triggers on the player's own buttons."
    ));
    assert!(has_note(
        &i,
        "Left out: 1 triggers on events CourseCraft has no match for."
    ));
}

#[test]
fn timeline_ticks_with_other_actions_become_timeline_triggers() {
    let mut f = slide(
        "a1",
        vec![shape("6ShapeAbcde", (0, 0, 100, 40), 1)],
        json!([]),
    );
    f["slideLayers"].as_array_mut().unwrap().push(json!({
        "kind": "slidelayer", "id": "6LayerAbcde", "objects": [],
        "timeline": { "duration": 3000, "events": [
            { "kind": "ontimelinetick", "time": 0, "actions": [act("pause_animations", "_this")] }
        ] } }));
    f["slideLayers"][0]["timeline"]["events"] = json!([
        { "kind": "ontimelinetick", "time": 0, "actions": [show("6ShapeAbcde")] },
        { "kind": "ontimelinetick", "time": 1500, "actions": [
            show("6ShapeAbcde"), act("show_slidelayer", "6LayerAbcde"), act("pause_animations", "6LayerAbcde")] },
    ]);
    let i = one(f);
    let ts = triggers(&i);
    assert_eq!(ts.len(), 2);
    assert_eq!(
        ts[0]["when"],
        json!({ "event": "timeline_reaches", "ms": 1500 })
    );
    assert_eq!(
        ts[0]["action"],
        json!({ "action": "show_layer", "layer": "6LayerAbcde" })
    );
    assert_eq!(
        ts[1]["action"],
        json!({ "action": "pause_timeline", "timeline": { "layer": "6LayerAbcde" } })
    );
    let layer = &slide_json(&i, 0)["layers"][0];
    assert_eq!(
        layer["triggers"],
        json!([{ "action": { "action": "pause_timeline" },
                 "when": { "event": "timeline_starts", "layer": "6LayerAbcde" } }])
    );
}

#[test]
fn variable_media_and_drop_events_map() {
    let vars = json!([{ "name": "Count", "type": "number", "value": 0 }]);
    let assets = json!([{ "kind": "asset", "id": 3, "url": "story_content/voice.mp3" }]);
    let watcher = button(
        "6WatchAbcde",
        0,
        json!([{ "kind": "onvarchanged", "varname": "Count", "actions": [hide("6WatchAbcde")] },
               { "kind": "onvarchanged", "varname": "_checked", "actions": [hide("6WatchAbcde")] }]),
    );
    let drag = button(
        "6DragAbcdef",
        50,
        json!([ev(
            "ondragconnect",
            json!([if_action(
                json!({ "kind": "or", "statements": [
                compare("$DropTargetId", "property", "eq", json!("6DropOneAbc"), "string"),
                compare("$DropTargetId", "property", "eq", json!("6DropTwoAbc"), "string")] }),
                json!([hide("6DragAbcdef")]),
                json!([])
            )])
        )]),
    );
    let one_t = shape("6DropOneAbc", (200, 0, 100, 40), 1);
    let two_t = shape("6DropTwoAbc", (200, 50, 100, 40), 1);
    let mut f = slide("a1", vec![watcher, drag, one_t, two_t], json!([]));
    f["slideLayers"][0]["audiolib"] = json!([{ "kind": "audio", "id": "6SoundAbcde", "assetId": 3,
        "events": [ev("onmediacomplete", json!([act("media_play", "6SoundAbcde")]))] }]);
    let i = pkg(
        &[f],
        vars,
        assets,
        vec![("story_content/voice.mp3", b"ID3\x03\x00".to_vec())],
    );
    let ts = triggers(&i);
    let whens: Vec<Value> = ts.iter().map(|t| t["when"].clone()).collect();
    assert!(whens.contains(&json!({ "event": "variable_changes", "variable": "Count" })));
    assert!(whens.contains(&json!({ "event": "state_changes", "object": "6WatchAbcde" })));
    assert!(whens.contains(
        &json!({ "event": "dropped_on", "object": "6DragAbcdef", "target": "6DropOneAbc" })
    ));
    assert!(whens.contains(
        &json!({ "event": "dropped_on", "object": "6DragAbcdef", "target": "6DropTwoAbc" })
    ));
    let media = ts
        .iter()
        .find(|t| t["when"]["event"] == "media_ends")
        .unwrap();
    assert_eq!(media["when"]["object"], "6SoundAbcde");
    assert_eq!(
        media["action"],
        json!({ "action": "play_media", "object": "6SoundAbcde" })
    );
    // The drop target test folds away: no condition is left.
    let drops: Vec<&Value> = ts
        .iter()
        .filter(|t| t["when"]["event"] == "dropped_on")
        .collect();
    assert!(drops.iter().all(|t| t.get("condition").is_none()));
}

#[test]
fn every_action_row_maps() {
    let vars = json!([
        { "name": "Flag", "type": "boolean", "value": false },
        { "name": "Score", "type": "number", "value": 0 },
        { "name": "Other", "type": "number", "value": 0 },
    ]);
    let assets = json!([{ "kind": "asset", "id": 3, "url": "story_content/voice.mp3" }]);
    let actions = json!([
        { "kind": "show_slidelayer", "hideOthers": "never", "transition": "appear", "objRef": r("_parent.6LayerAbcde") },
        act("hide_slidelayer", "6LayerAbcde"),
        act("gotoplay", "_player.6SceneAbcde.b2"),
        act("gotoplay", "_parent.b2"),
        { "kind": "history_prev" },
        { "kind": "nextviewedslide" },
        { "kind": "playnextdrawslide" },
        { "kind": "setobjstate", "objRef": r("6TargetAbcd"), "stateRef": r("_default_Visited") },
        { "kind": "setobjstate", "objRef": r("6TargetAbcd"), "stateRef": r("_default") },
        adjust("_player.Flag", "toggle", Value::Null),
        adjust("_player.Score", "set", json!({ "type": "number", "value": "7" })),
        adjust("_player.Score", "add", json!({ "type": "var", "value": "_player.#Other" })),
        act("media_play", "6SoundAbcde"),
        act("media_pause", "6SoundAbcde"),
        act("media_toggle", "6SoundAbcde"),
        { "kind": "media_seek", "objRef": r("6SoundAbcde"), "position": 0 },
        act("pause_animations", "_parent"),
        act("resume_timeline", "a2"),
        { "kind": "open_url", "url": "https://example.org/page", "window": "_blank" },
        { "kind": "close_player" },
        { "kind": "set_course_status", "status": true },
        show("6TargetAbcd"),
        hide("6TargetAbcd"),
        { "kind": "set_enabled", "objRef": r("6TargetAbcd"), "enabled": { "type": "boolean", "value": false } },
    ]);
    let b = button("6ButtonAbcd", 0, json!([ev("onrelease", actions)]));
    let t = with_states(
        shape("6TargetAbcd", (0, 100, 100, 40), 1),
        &["_default_Visited"],
    );
    let mut f = slide("a2", vec![b, t], json!([]));
    f["slideLayers"].as_array_mut().unwrap().push(json!({
        "kind": "slidelayer", "id": "6LayerAbcde", "objects": [], "timeline": { "duration": 3000 } }));
    f["slideLayers"][0]["audiolib"] =
        json!([{ "kind": "audio", "id": "6SoundAbcde", "assetId": 3 }]);
    let i = pkg(
        &[f, file("b2")],
        vars,
        assets,
        vec![("story_content/voice.mp3", b"ID3\x03\x00".to_vec())],
    );
    let ts = triggers(&i);
    let got: Vec<Value> = ts.iter().map(|t| t["action"].clone()).collect();
    assert_eq!(
        got,
        [
            json!({ "action": "show_layer", "layer": "6LayerAbcde" }),
            json!({ "action": "hide_layer", "layer": "6LayerAbcde" }),
            json!({ "action": "jump_to_slide", "target": { "id": "slide-2" } }),
            json!({ "action": "jump_to_slide", "target": { "id": "slide-2" } }),
            json!({ "action": "jump_to_slide", "target": "previous" }),
            json!({ "action": "jump_to_slide", "target": "next" }),
            json!({ "action": "jump_to_slide", "target": "next" }),
            json!({ "action": "change_state", "object": "6TargetAbcd", "state": "visited" }),
            json!({ "action": "change_state", "object": "6TargetAbcd", "state": "normal" }),
            json!({ "action": "set_variable", "variable": "Flag", "op": "toggle" }),
            json!({ "action": "set_variable", "variable": "Score", "op": "assign", "value": 7.0 }),
            json!({ "action": "set_variable", "variable": "Score", "op": "add",
                    "value": { "variable": "Other" } }),
            json!({ "action": "play_media", "object": "6SoundAbcde" }),
            json!({ "action": "pause_media", "object": "6SoundAbcde" }),
            json!({ "action": "toggle_media", "object": "6SoundAbcde" }),
            json!({ "action": "stop_media", "object": "6SoundAbcde" }),
            json!({ "action": "pause_timeline" }),
            json!({ "action": "resume_timeline", "timeline": "slide" }),
            json!({ "action": "open_url", "url": "https://example.org/page" }),
            json!({ "action": "exit_course" }),
            json!({ "action": "complete_course", "status": "completed" }),
            json!({ "action": "change_state", "object": "6TargetAbcd", "state": "normal" }),
            json!({ "action": "change_state", "object": "6TargetAbcd", "state": "hidden" }),
            json!({ "action": "change_state", "object": "6TargetAbcd", "state": "disabled" }),
        ]
    );
    let s = slide_json(&i, 0);
    // Only ever shown beside the other layers.
    assert_eq!(s["layers"][0]["hide_other_layers"], false);
    // Disabling needs the state on the object.
    let target = s["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == "6TargetAbcd")
        .unwrap()
        .clone();
    let names: Vec<&str> = target["states"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"disabled"), "{names:?}");
}

#[test]
fn actions_with_no_match_are_dropped_and_counted() {
    let vars = json!([{ "name": "Label", "type": "string", "value": "" }]);
    let actions = json!([
        act("gotoplay", "_player.6SceneAbcde.gone"),
        { "kind": "setobjstate", "objRef": r("6TargetAbcd"), "stateRef": r("_default_Missing") },
        { "kind": "open_url", "url": "javascript:alert(1)" },
        adjust("_player.Unknown", "set", json!({ "type": "boolean", "value": true })),
        adjust("_player.Label", "add", json!({ "type": "number", "value": 1 })),
        { "kind": "exe_animation", "id": "6AnimAbcdef", "objRef": r("6TargetAbcd") },
        show("6GhostAbcde"),
    ]);
    let b = button("6ButtonAbcd", 0, json!([ev("onrelease", actions)]));
    let t = shape("6TargetAbcd", (0, 100, 100, 40), 1);
    let i = pkg(
        &[slide("a1", vec![b, t], json!([]))],
        vars,
        json!([]),
        vec![],
    );
    assert!(triggers(&i).is_empty(), "{:#?}", triggers(&i));
    assert!(has_note(
        &i,
        "Left out: 1 triggers that jump to a slide that was not imported."
    ));
    assert!(has_note(
        &i,
        "Left out: 1 triggers that change an object to a state it does not have."
    ));
    assert!(has_note(
        &i,
        "Left out: 3 triggers with actions CourseCraft has no match for."
    ));
    assert!(has_note(
        &i,
        "Left out: 1 triggers that change a variable that was not imported."
    ));
    assert!(has_note(
        &i,
        "Left out: 1 triggers that name an object, group or layer that was left out."
    ));
}

#[test]
fn a_plain_group_is_shown_member_by_member() {
    let g = json!({ "kind": "objgroup", "id": "6GroupAbcde", "xPos": 0, "yPos": 0, "width": 400, "height": 300,
        "objects": [shape("6MemberOneA", (0, 0, 100, 40), 1), shape("6MemberTwoA", (0, 50, 100, 40), 1)] });
    let b = button(
        "6ButtonAbcd",
        200,
        json!([ev("onrelease", json!([show("6GroupAbcde")]))]),
    );
    let i = one(slide("a1", vec![g, b], json!([])));
    let objects: Vec<Value> = triggers(&i)
        .iter()
        .map(|t| t["action"]["object"].clone())
        .collect();
    assert_eq!(objects, [json!("6MemberOneA"), json!("6MemberTwoA")]);
}

#[test]
fn action_groups_are_inlined_from_the_object_and_the_slide() {
    let vars = json!([{ "name": "N", "type": "number", "value": 0 }]);
    let b = with(
        button(
            "6ButtonAbcd",
            0,
            json!([ev(
                "onrelease",
                json!([group_call("Own"), { "kind": "exe_actiongroup", "id": "Shared" }])
            )]),
        ),
        "actionGroups",
        json!({ "Own": { "kind": "actiongroup", "actions": [hide("_this")] } }),
    );
    let mut f = slide("a1", vec![b], json!([]));
    f["actionGroups"] = json!({ "Shared": { "kind": "actiongroup", "actions": [
        adjust("_player.N", "add", json!({ "type": "number", "value": 1 }))] } });
    let i = pkg(&[f], vars, json!([]), vec![]);
    let got: Vec<Value> = triggers(&i).iter().map(|t| t["action"].clone()).collect();
    assert_eq!(
        got,
        [
            json!({ "action": "change_state", "object": "6ButtonAbcd", "state": "hidden" }),
            json!({ "action": "set_variable", "variable": "N", "op": "add", "value": 1.0 }),
        ]
    );
}

#[test]
fn action_group_nesting_stops_at_the_depth_limit_and_cycles_are_cut() {
    let vars = json!([{ "name": "N", "type": "number", "value": 0 }]);
    // G0 → G1 → … → G19, each adding 1; only the first MAX_ACTION_DEPTH levels run.
    let mut groups = serde_json::Map::new();
    for n in 0..20 {
        let mut actions = vec![adjust(
            "_player.N",
            "add",
            json!({ "type": "number", "value": 1 }),
        )];
        actions.push(json!({ "kind": "exe_actiongroup", "id": format!("G{}", n + 1) }));
        groups.insert(
            format!("G{n}"),
            json!({ "kind": "actiongroup", "actions": actions }),
        );
    }
    // A → B → A.
    groups.insert(
        "A".into(),
        json!({ "kind": "actiongroup", "actions": [
        hide("6ButtonAbcd"), { "kind": "exe_actiongroup", "id": "B" }] }),
    );
    groups.insert(
        "B".into(),
        json!({ "kind": "actiongroup", "actions": [
        show("6ButtonAbcd"), { "kind": "exe_actiongroup", "id": "A" }] }),
    );
    let deep = button(
        "6ButtonAbcd",
        0,
        json!([ev(
            "onrelease",
            json!([{ "kind": "exe_actiongroup", "id": "G0" }])
        )]),
    );
    let looped = button(
        "6LoopsAbcde",
        50,
        json!([ev(
            "onrelease",
            json!([{ "kind": "exe_actiongroup", "id": "A" }])
        )]),
    );
    let mut f = slide("a1", vec![deep, looped], json!([]));
    f["actionGroups"] = Value::Object(groups);
    let i = pkg(&[f], vars, json!([]), vec![]);
    let ts = triggers(&i);
    let adds = ts
        .iter()
        .filter(|t| t["when"]["object"] == "6ButtonAbcd")
        .count();
    assert_eq!(adds, MAX_ACTION_DEPTH);
    assert!(has_note(
        &i,
        "Left out: 1 action groups nested past the limit of 16."
    ));
    let loop_states: Vec<Value> = ts
        .iter()
        .filter(|t| t["when"]["object"] == "6LoopsAbcde")
        .map(|t| t["action"]["state"].clone())
        .collect();
    assert_eq!(loop_states, [json!("hidden"), json!("normal")]);
    assert!(has_note(
        &i,
        "Left out: 1 action groups that call themselves (the loop was cut)."
    ));
}

#[test]
fn if_branches_become_conditions_and_else_is_the_opposite() {
    let vars = json!([
        { "name": "Score", "type": "number", "value": 0 },
        { "name": "Done", "type": "boolean", "value": false },
        { "name": "Low", "type": "boolean", "value": false },
    ]);
    let test = json!({ "kind": "and", "statements": [
        compare("_player.#Score", "var", "gte", json!(3), "number"),
        compare("_player.#Done", "var", "eq", json!(true), "boolean")] });
    let b = button(
        "6ButtonAbcd",
        0,
        json!([ev(
            "onrelease",
            json!([if_action(
                test,
                json!([hide("6ButtonAbcd")]),
                json!([
                    show("6ButtonAbcd"),
                    if_action(
                        compare("_player.#Score", "var", "lt", json!(1), "number"),
                        json!([adjust(
                            "_player.Low",
                            "set",
                            json!({ "type": "boolean", "value": true })
                        )]),
                        json!([])
                    )
                ])
            )])
        )]),
    );
    let i = pkg(&[slide("a1", vec![b], json!([]))], vars, json!([]), vec![]);
    let ts = triggers(&i);
    // Nothing in the branches changes what the tests read: the tests are kept as they are.
    assert!(course_json(&i)["variables"].as_array().unwrap().len() == 3);
    let both = json!({ "all": [
        { "compare": { "variable": "Score", "op": "ge", "value": 3.0 } },
        { "compare": { "variable": "Done", "op": "eq", "value": true } }] });
    assert_eq!(ts[0]["condition"], both);
    assert_eq!(ts[1]["condition"], json!({ "not": both }));
    assert_eq!(
        ts[2]["condition"],
        json!({ "all": [{ "not": both }, { "compare": { "variable": "Score", "op": "lt", "value": 1.0 } }] })
    );
}

#[test]
fn object_state_tests_map_to_object_state_conditions() {
    let choice = with_states(
        shape("6ChoiceAbcd", (0, 0, 100, 40), 1),
        &["_default_Selected", "_default_Visited"],
    );
    let plain = shape("6PlainAbcde", (0, 50, 100, 40), 1);
    let then = json!([hide("6ButtonAbcd")]);
    let tests = [
        compare(
            "_parent.6ChoiceAbcd.#_checked",
            "var",
            "eq",
            json!(true),
            "boolean",
        ),
        compare(
            "6ChoiceAbcd.#_state",
            "var",
            "eq",
            json!("_default_Visited"),
            "string",
        ),
        compare(
            "6ChoiceAbcd.$OnStage",
            "property",
            "eq",
            json!(false),
            "boolean",
        ),
        compare("6PlainAbcde.#_visited", "var", "eq", json!(true), "boolean"),
        compare(
            "6PlainAbcde.#_visited",
            "var",
            "noteq",
            json!(true),
            "boolean",
        ),
        compare("#_hover", "var", "eq", json!(true), "boolean"),
    ];
    let actions: Vec<Value> = tests
        .iter()
        .map(|t| if_action(t.clone(), then.clone(), json!([])))
        .collect();
    let b = button(
        "6ButtonAbcd",
        100,
        json!([ev("onrelease", Value::Array(actions))]),
    );
    let i = one(slide("a1", vec![choice, plain, b], json!([])));
    let ts = triggers(&i);
    let conds: Vec<Value> = ts.iter().map(|t| t["condition"].clone()).collect();
    assert_eq!(
        conds,
        [
            json!({ "object_state": { "object": "6ChoiceAbcd", "state": "selected", "is": true } }),
            json!({ "object_state": { "object": "6ChoiceAbcd", "state": "visited", "is": true } }),
            json!({ "object_state": { "object": "6ChoiceAbcd", "state": "hidden", "is": true } }),
            // A state the object does not have is never true: that trigger is gone, and its
            // opposite always holds.
            Value::Null,
        ]
    );
    assert!(has_note(
        &i,
        "Left out: 1 triggers under a condition CourseCraft cannot express."
    ));
}

#[test]
fn generated_machinery_is_left_out_with_one_count_note() {
    let b = with(
        button(
            "6ButtonAbcd",
            0,
            json!([
                ev("onrollover", json!([group_call("ActGrpSetHoverState")])),
                ev("onpress", json!([group_call("ActGrpSetDownState")])),
                ev(
                    "onrelease",
                    json!([
                    adjust("_hover", "set", json!({ "type": "boolean", "value": false })),
                    { "kind": "exe_actiongroup", "id": "_player._setstates", "scopeRef": r("_this") },
                    { "kind": "eval_interaction", "id": "_parent.6InterAbcde" },
                    { "kind": "exe_actiongroup", "id": "ReviewInt_6InterAbcde" },
                    { "kind": "exe_actiongroup", "id": "6ButtonAbcd_6InterAbcde" },
                    hide("6ButtonAbcd")])
                ),
            ]),
        ),
        "actionGroups",
        json!({ "ActGrpSetHoverState": { "kind": "actiongroup", "actions": [
                    adjust("_hover", "set", json!({ "type": "boolean", "value": true }))] },
                "ActGrpSetDownState": { "kind": "actiongroup", "actions": [] },
                "6ButtonAbcd_6InterAbcde": { "kind": "actiongroup", "actions": [show("6ButtonAbcd")] } }),
    );
    let events = json!([
        ev(
            "onbeforeslidein",
            json!([if_action(
                compare("$WindowId", "property", "eq", json!("_frame"), "string"),
                json!([{ "kind": "set_frame_layout", "name": "x" }]),
                json!([{ "kind": "set_window_control_layout", "name": "x" }])
            )])
        ),
        ev(
            "ontransitionin",
            json!([adjust(
                "_player.LastSlideViewed_6CourseAbcd",
                "set",
                json!({ "type": "string", "value": "_player." })
            )])
        ),
    ]);
    let i = one(slide("a1", vec![b], events));
    let ts = triggers(&i);
    assert_eq!(ts.len(), 1);
    assert_eq!(ts[0]["action"]["state"], "hidden");
    let machinery: Vec<String> = notes(&i)
        .into_iter()
        .filter(|n| n.contains("actions Storyline generates"))
        .collect();
    assert_eq!(machinery.len(), 1, "{machinery:?}");
    assert!(
        machinery[0].starts_with("Slide 1: Left out: 10 actions"),
        "{machinery:?}"
    );
    // The hover-only event made nothing to leave out as an event.
    assert!(!has_note(&i, "events CourseCraft has no match for"));
}

#[test]
fn objects_only_review_shows_are_noted() {
    let mut f = slide(
        "a1",
        vec![shape("6InterAbcde_CorrectReview", (0, 0, 100, 40), 1)],
        json!([ev(
            "ontransitionin",
            json!([if_action(
                compare(
                    "_player.#ReviewMode_6QuizAbcdef",
                    "var",
                    "eq",
                    json!(true),
                    "boolean"
                ),
                json!([{ "kind": "exe_actiongroup", "id": "ReviewInt_6InterAbcde" }]),
                json!([])
            )])
        )]),
    );
    f["actionGroups"] = json!({ "ReviewInt_6InterAbcde": { "kind": "actiongroup", "actions": [
        show("6InterAbcde_CorrectReview")] } });
    let i = one(f);
    assert!(triggers(&i).is_empty());
    assert!(has_note(
        &i,
        "Slide 1: 1 objects start hidden and no rebuilt trigger shows them"
    ));
}

#[test]
fn triggers_past_the_slide_limit_are_left_out() {
    let vars = json!([{ "name": "N", "type": "number", "value": 0 }]);
    let actions: Vec<Value> = (0..MAX_TRIGGERS_PER_SLIDE + 5)
        .map(|_| adjust("_player.N", "add", json!({ "type": "number", "value": 1 })))
        .collect();
    let b = button(
        "6ButtonAbcd",
        0,
        json!([ev("onrelease", Value::Array(actions))]),
    );
    let i = pkg(&[slide("a1", vec![b], json!([]))], vars, json!([]), vec![]);
    assert_eq!(triggers(&i).len(), MAX_TRIGGERS_PER_SLIDE);
    assert!(has_note(
        &i,
        "Left out: 5 triggers past the limit of 2,000 per slide."
    ));
}

#[test]
fn hostile_references_never_break_the_course() {
    let vars = json!([{ "name": "N", "type": "number", "value": 0 }]);
    let actions = json!([
        act("show", ""),
        act("hide", "_parent._parent._parent"),
        act("setobjstate", "_player.x"),
        { "kind": "show_slidelayer", "objRef": 5 },
        { "kind": "exe_actiongroup" },
        { "kind": "exe_actiongroup", "id": "...." },
        { "kind": "if_action" },
        { "kind": "if_action", "condition": { "statement": { "kind": "and", "statements": [] } },
          "thenActions": [adjust("_player.N", "divide", json!({ "type": "number", "value": 0 }))] },
        adjust("_player.N", "add", json!({ "type": "number", "value": "NaN" })),
        { "kind": "media_seek", "objRef": r("6ButtonAbcd"), "position": 5 },
        { "kind": "gotoplay" },
        { "kind": "hide_slidelayer", "objRef": r("_parent") },
        7,
    ]);
    let b = button(
        "6ButtonAbcd",
        0,
        json!([ev("onrelease", actions), 3, { "kind": 9 }]),
    );
    let i = pkg(
        &[slide("a1", vec![b], json!(["x"]))],
        vars,
        json!([]),
        vec![],
    );
    // Only the NaN add survives, as 0.
    let ts = triggers(&i);
    assert_eq!(ts.len(), 1, "{ts:#?}");
    assert_eq!(ts[0]["action"]["value"], 0.0);
}

#[test]
fn nested_branches_that_explode_stay_bounded() {
    let vars = json!([{ "name": "N", "type": "number", "value": 0 }]);
    // Each group tests N and calls the next one twice in each branch: 4^15 paths, with a
    // condition that grows one part per level.
    let mut groups = serde_json::Map::new();
    for n in 0..16 {
        let next = json!({ "kind": "exe_actiongroup", "id": format!("G{}", n + 1) });
        let body = if n == 15 {
            json!([adjust(
                "_player.N",
                "add",
                json!({ "type": "number", "value": 1 })
            )])
        } else {
            json!([if_action(
                compare("_player.#N", "var", "gte", json!(n), "number"),
                json!([next.clone(), next.clone()]),
                json!([next.clone(), next])
            )])
        };
        groups.insert(
            format!("G{n}"),
            json!({ "kind": "actiongroup", "actions": body }),
        );
    }
    let b = button(
        "6ButtonAbcd",
        0,
        json!([ev(
            "onrelease",
            json!([{ "kind": "exe_actiongroup", "id": "G0" }])
        )]),
    );
    let mut f = slide("a1", vec![b], json!([]));
    f["actionGroups"] = Value::Object(groups);
    let started = std::time::Instant::now();
    let i = pkg(&[f], vars, json!([]), vec![]);
    assert!(started.elapsed().as_secs() < 30);
    let ts = triggers(&i);
    assert!(ts.len() <= MAX_TRIGGERS_PER_SLIDE);
    assert!(
        has_note(&i, "triggers past the limit of 2,000 per slide"),
        "{:#?}",
        notes(&i)
    );
}

#[test]
fn oversized_conditions_are_left_out() {
    let vars = json!([{ "name": "N", "type": "number", "value": 0 }]);
    let parts = |count: i64, from: i64| -> Value {
        let list: Vec<Value> = (from..from + count)
            .map(|n| compare("_player.#N", "var", "noteq", json!(n), "number"))
            .collect();
        json!({ "kind": "and", "statements": list })
    };
    // Past 256 parts an `and` is not read at all (never cut short).
    let wide = button(
        "6ButtonAbcd",
        0,
        json!([ev(
            "onrelease",
            json!([if_action(
                parts(300, 0),
                json!([hide("6ButtonAbcd")]),
                json!([])
            )])
        )]),
    );
    // Two tests of 200 parts each make a condition over 256 parts.
    let nested = button(
        "6NestedAbcd",
        50,
        json!([ev(
            "onrelease",
            json!([if_action(
                parts(200, 0),
                json!([if_action(
                    parts(200, 1000),
                    json!([hide("6NestedAbcd")]),
                    json!([])
                )]),
                json!([])
            )])
        )]),
    );
    let i = pkg(
        &[slide("a1", vec![wide, nested], json!([]))],
        vars,
        json!([]),
        vec![],
    );
    assert!(triggers(&i).is_empty(), "{:#?}", triggers(&i));
    assert!(has_note(
        &i,
        "Left out: 1 triggers under a condition CourseCraft cannot express."
    ));
    assert!(has_note(
        &i,
        "Left out: 1 triggers whose conditions are too large"
    ));
}

/// A `when`, action and condition of each trigger, for order checks.
fn plan(i: &Imported) -> Vec<(Value, Value)> {
    triggers(i)
        .into_iter()
        .map(|t| {
            (
                t["action"].clone(),
                t.get("condition").cloned().unwrap_or(Value::Null),
            )
        })
        .collect()
}

#[test]
fn a_toggle_saves_its_test_before_the_branches_run() {
    let vars = json!([{ "name": "X", "type": "boolean", "value": false }]);
    let b = button(
        "6ButtonAbcd",
        0,
        json!([ev(
            "onrelease",
            json!([if_action(
                compare("_player.#X", "var", "eq", json!(true), "boolean"),
                json!([adjust(
                    "_player.X",
                    "set",
                    json!({ "type": "boolean", "value": false })
                )]),
                json!([adjust(
                    "_player.X",
                    "set",
                    json!({ "type": "boolean", "value": true })
                )])
            )])
        )]),
    );
    let i = pkg(&[slide("a1", vec![b], json!([]))], vars, json!([]), vec![]);
    let set = |var: &str, v: bool| json!({ "action": "set_variable", "variable": var, "op": "assign", "value": v });
    let saved = |v: bool| json!({ "compare": { "variable": "Import_If_1", "op": if v { "eq" } else { "ne" }, "value": true } });
    assert_eq!(
        plan(&i),
        [
            (set("Import_If_1", false), Value::Null),
            (
                set("Import_If_1", true),
                json!({ "compare": { "variable": "X", "op": "eq", "value": true } })
            ),
            (set("X", false), saved(true)),
            (set("X", true), saved(false)),
        ]
    );
    let c = course_json(&i);
    assert!(
        c["variables"]
            .as_array()
            .unwrap()
            .contains(&json!({ "name": "Import_If_1", "value": false }))
    );
    assert!(has_note(&i, "1 if/else triggers change what they test"));
}

#[test]
fn a_branch_that_changes_its_test_still_runs_whole() {
    let vars = json!([{ "name": "Seen", "type": "boolean", "value": false }]);
    let b = button(
        "6ButtonAbcd",
        0,
        json!([ev(
            "onrelease",
            json!([if_action(
                compare("_player.#Seen", "var", "eq", json!(false), "boolean"),
                json!([
                    adjust(
                        "_player.Seen",
                        "set",
                        json!({ "type": "boolean", "value": true })
                    ),
                    act("show_slidelayer", "6LayerAbcde")
                ]),
                json!([])
            )])
        )]),
    );
    let mut f = slide("a1", vec![b], json!([]));
    f["slideLayers"].as_array_mut().unwrap().push(json!({
        "kind": "slidelayer", "id": "6LayerAbcde", "objects": [], "timeline": { "duration": 3000 } }));
    let i = pkg(&[f], vars, json!([]), vec![]);
    let p = plan(&i);
    assert_eq!(p.len(), 4, "{p:#?}");
    // The answer is saved before Seen changes; the layer is shown on the saved answer.
    assert_eq!(p[0].0["variable"], "Import_If_1");
    assert_eq!(
        p[1].1,
        json!({ "compare": { "variable": "Seen", "op": "eq", "value": false } })
    );
    assert_eq!(p[2].0["variable"], "Seen");
    assert_eq!(
        p[3].0,
        json!({ "action": "show_layer", "layer": "6LayerAbcde" })
    );
    assert_eq!(
        p[3].1,
        json!({ "compare": { "variable": "Import_If_1", "op": "eq", "value": true } })
    );
}

#[test]
fn drops_make_their_objects_draggable() {
    let drag = button(
        "6DragAbcdef",
        0,
        json!([ev(
            "ondragconnect",
            json!([if_action(
                compare(
                    "$DropTargetId",
                    "property",
                    "eq",
                    json!("6DropOneAbc"),
                    "string"
                ),
                json!([hide("6DragAbcdef")]),
                json!([])
            )])
        )]),
    );
    let i = one(slide(
        "a1",
        vec![drag, shape("6DropOneAbc", (200, 0, 100, 40), 1)],
        json!([]),
    ));
    assert_eq!(triggers(&i).len(), 1);
    // No question holds the dragged object, so it becomes draggable onto its target.
    let drag = slide_json(&i, 0)["objects"][0].clone();
    assert_eq!(drag["drag"], json!({ "targets": ["6DropOneAbc"] }));
    assert!(!has_note(&i, "drop triggers"));
}

#[test]
fn an_objects_pause_with_no_target_pauses_its_own_timeline() {
    let b = button(
        "6ButtonAbcd",
        0,
        json!([ev(
            "onrelease",
            json!([{ "kind": "pause_animations" }, act("resume_timeline", "_this")])
        )]),
    );
    let i = one(slide("a1", vec![b], json!([])));
    let actions: Vec<Value> = triggers(&i).iter().map(|t| t["action"].clone()).collect();
    assert_eq!(
        actions,
        [
            json!({ "action": "pause_timeline" }),
            json!({ "action": "resume_timeline" })
        ]
    );
}

#[test]
fn copies_of_a_large_test_are_charged_against_the_budget() {
    let vars = json!([{ "name": "N", "type": "number", "value": 0 }]);
    // A test of 250 comparisons (within the per-trigger size) over 2,100 actions: every copy of
    // the test into a branch item is charged, so the slide budget runs out before the end.
    let list: Vec<Value> = (0..250)
        .map(|n| compare("_player.#N", "var", "noteq", json!(n), "number"))
        .collect();
    let test = json!({ "kind": "and", "statements": list });
    let then: Vec<Value> = (0..2_100).map(|_| hide("6ButtonAbcd")).collect();
    let b = button(
        "6ButtonAbcd",
        0,
        json!([ev(
            "onrelease",
            json!([if_action(test, Value::Array(then), json!([]))])
        )]),
    );
    let i = pkg(&[slide("a1", vec![b], json!([]))], vars, json!([]), vec![]);
    let ts = triggers(&i);
    assert!(!ts.is_empty());
    assert!(ts.len() < MAX_TRIGGERS_PER_SLIDE, "{}", ts.len());
    let nodes: usize = ts
        .iter()
        .filter_map(|t| t.get("condition"))
        .map(|c| super::conditions::size(c, usize::MAX))
        .sum();
    assert!(nodes <= 500_000, "{nodes}");
    assert!(
        has_note(&i, "triggers whose conditions are too large"),
        "{:#?}",
        notes(&i)
    );
}

#[test]
fn a_compare_of_two_variables_of_different_kinds_is_left_out() {
    let vars = json!([
        { "name": "Score", "type": "number", "value": 0 },
        { "name": "Best", "type": "number", "value": 0 },
        { "name": "Name", "type": "string", "value": "" },
    ]);
    let b = button(
        "6ButtonAbcd",
        0,
        json!([ev(
            "onrelease",
            json!([
                if_action(
                    compare("_player.#Score", "var", "eq", json!("_player.#Best"), "var"),
                    json!([hide("6ButtonAbcd")]),
                    json!([])
                ),
                if_action(
                    compare("_player.#Score", "var", "eq", json!("_player.#Name"), "var"),
                    json!([show("6ButtonAbcd")]),
                    json!([])
                )
            ])
        )]),
    );
    let i = pkg(&[slide("a1", vec![b], json!([]))], vars, json!([]), vec![]);
    let ts = triggers(&i);
    assert_eq!(ts.len(), 1, "{ts:#?}");
    assert_eq!(
        ts[0]["condition"],
        json!({ "compare": { "variable": "Score", "op": "eq", "value": { "variable": "Best" } } })
    );
    assert!(has_note(
        &i,
        "Left out: 1 triggers under a condition CourseCraft cannot express."
    ));
}

#[test]
fn the_import_wide_trigger_budgets_leave_the_rest_out_with_one_note() {
    use super::limits::{Budgets, TEST_BUDGETS};
    let click = |id: &str| {
        button(
            id,
            0,
            json!([ev("onrelease", json!([hide(id), show(id), hide(id)]))]),
        )
    };
    let files = [
        slide("a1", vec![click("6ButtonAbcd")], json!([])),
        slide("a2", vec![click("6ButtonBcde")], json!([])),
    ];
    let low = |actions, cond_nodes| {
        TEST_BUDGETS.with(|b| {
            b.set(Some(Budgets {
                actions,
                cond_nodes,
                spent: false,
            }));
        });
    };
    // Four actions: the first slide's three, then one of the second's.
    low(4, usize::MAX);
    let i = pkg(&files, json!([]), json!([]), vec![]);
    let first = slide_json(&i, 0)["triggers"].as_array().unwrap().len();
    let second = slide_json(&i, 1)["triggers"].as_array().unwrap().len();
    assert_eq!((first, second), (3, 1));
    let budget_notes = notes(&i)
        .iter()
        .filter(|n| n.contains("limit of 500,000 expanded actions"))
        .count();
    assert_eq!(budget_notes, 1, "{:#?}", notes(&i));
    // Condition nodes: an if on the second slide finds the budget spent.
    let vars = json!([{ "name": "Score", "type": "number", "value": 0 }]);
    let iffy = button(
        "6ButtonBcde",
        0,
        json!([ev(
            "onrelease",
            json!([if_action(
                compare("_player.#Score", "var", "gt", json!(1), "number"),
                json!([hide("6ButtonBcde")]),
                json!([])
            )])
        )]),
    );
    low(usize::MAX, 0);
    let i = pkg(
        &[slide("a1", vec![iffy], json!([]))],
        vars,
        json!([]),
        vec![],
    );
    TEST_BUDGETS.with(|b| b.set(None));
    assert!(triggers(&i).is_empty());
    assert!(
        has_note(&i, "5,000,000 condition nodes"),
        "{:#?}",
        notes(&i)
    );
}
