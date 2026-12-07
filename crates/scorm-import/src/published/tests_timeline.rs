//! Timeline, states and animations of published slides (M78 Task 5). Every package is built by
//! the test code; nothing comes from a sample.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::{Value, json};

use super::states::{StateName, state_name};
use super::tests_course::{course_json, notes, png};
use super::tests_objects::{by_id, objects, rect_node, run, shape, slide, text_entry, with};
use crate::Imported;

fn rects() -> Value {
    json!({ "commandset-1": rect_node("#FF0000"), "commandset-2": rect_node("#0000FF") })
}

fn tick(time: u64, actions: Value) -> Value {
    json!({ "kind": "ontimelinetick", "time": time, "actions": actions })
}

fn show(target: &str) -> Value {
    json!({ "kind": "show", "transition": "appear", "objRef": { "type": "string", "value": target } })
}

fn show_custom(target: &str, anim: &str) -> Value {
    json!({ "kind": "show", "transition": "custom", "animationId": anim, "reverse": false,
            "objRef": { "type": "string", "value": target } })
}

fn hide(target: &str) -> Value {
    json!({ "kind": "hide", "transition": "appear", "objRef": { "type": "string", "value": target } })
}

fn hide_custom(target: &str, anim: &str) -> Value {
    json!({ "kind": "hide", "transition": "custom", "animationId": anim, "reverse": false,
            "objRef": { "type": "string", "value": target } })
}

fn group(kind: &str, id: &str, children: Vec<Value>) -> Value {
    json!({ "kind": kind, "id": id, "xPos": 0, "yPos": 0, "width": 400, "height": 300,
            "objects": children })
}

fn one_slide(objs: Vec<Value>, events: Vec<Value>) -> Imported {
    run(slide(objs, events), vec![], rects(), vec![])
}

fn first_slide(i: &Imported) -> Value {
    course_json(i)["scenes"][0]["slides"][0].clone()
}

#[test]
fn show_and_hide_ticks_give_start_and_end_times() {
    let a = shape("a", (0, 0, 100, 50), 1);
    let b = shape("b", (0, 60, 100, 50), 1);
    let c = shape("c", (0, 0, 100, 50), 1);
    let d = shape("d", (0, 60, 100, 50), 1);
    let g = group("objgroup", "g", vec![c, d]);
    let events = vec![
        tick(0, json!([show("a")])),
        tick(1500, json!([show("b"), show("g"), show("g.d")])),
        tick(2000, json!([show("g.d")])),
        tick(4000, json!([hide("b")])),
    ];
    let i = one_slide(vec![a, b, g], events);
    let objs = objects(&i);
    assert_eq!(by_id(&objs, "a")["timing"], json!({ "start_ms": 0 }));
    assert_eq!(
        by_id(&objs, "b")["timing"],
        json!({ "start_ms": 1500, "end_ms": 4000 })
    );
    // A child with no tick of its own takes its group's.
    assert_eq!(by_id(&objs, "c")["timing"], json!({ "start_ms": 1500 }));
    // The earliest show wins.
    assert_eq!(by_id(&objs, "d")["timing"], json!({ "start_ms": 1500 }));
}

#[test]
fn objects_no_tick_shows_start_hidden_only_when_a_trigger_shows_them() {
    let a = shape("a", (0, 0, 100, 50), 1);
    let shown_on_click = shape("pop", (0, 60, 100, 50), 1);
    let shown_in_group = shape("deep", (0, 120, 100, 50), 1);
    let free = shape("free", (0, 180, 100, 50), 1);
    let a = with(
        a,
        "events",
        json!([{ "kind": "onrelease", "actions": [
            show("pop"),
            { "kind": "exe_actiongroup", "id": "Reveal", "scopeRef": { "type": "string", "value": "_this" } }
        ] }]),
    );
    let a = with(
        a,
        "actionGroups",
        json!({ "Reveal": { "kind": "actiongroup", "actions": [
            { "kind": "if_action", "condition": { "statement": { "kind": "compare" } },
              "thenActions": [show("deep")], "elseActions": [] } ] },
            "ActGrpSetHoverState": { "kind": "actiongroup", "actions": [show("free")] } }),
    );
    let i = one_slide(
        vec![a, shown_on_click, shown_in_group, free],
        vec![tick(0, json!([show("a")]))],
    );
    let objs = objects(&i);
    assert_eq!(by_id(&objs, "pop")["initial_state"], "hidden");
    assert_eq!(by_id(&objs, "deep")["initial_state"], "hidden");
    // Shown only by state machinery: visible from 0.
    assert_eq!(by_id(&objs, "free")["initial_state"], "normal");
    assert_eq!(by_id(&objs, "a")["initial_state"], "normal");
}

#[test]
fn a_trigger_shown_group_hides_its_members() {
    let g = group(
        "objgroup",
        "g",
        vec![
            shape("c", (0, 0, 100, 50), 1),
            shape("d", (0, 60, 100, 50), 1),
        ],
    );
    let s = with(
        slide(vec![g], vec![]),
        "events",
        json!([{ "kind": "onslidestart", "actions": [] }]),
    );
    let mut s = s;
    s["slideLayers"][0]["objects"][0]["events"] =
        json!([{ "kind": "onrelease", "actions": [show("g")] }]);
    let i = run(s, vec![], rects(), vec![]);
    let objs = objects(&i);
    assert_eq!(by_id(&objs, "c")["initial_state"], "hidden");
    assert_eq!(by_id(&objs, "d")["initial_state"], "hidden");
}

#[test]
fn state_names_map_built_ins_compounds_and_custom_names() {
    let named = |s: &str| StateName::Named(s.to_owned());
    assert_eq!(state_name("_default"), StateName::Normal);
    assert_eq!(state_name("_default_Hover"), named("hover"));
    assert_eq!(state_name("_default_Down"), named("down"));
    assert_eq!(state_name("_default_Selected"), named("selected"));
    assert_eq!(state_name("_default_Visited"), named("visited"));
    assert_eq!(state_name("_default_Disabled"), named("disabled"));
    assert_eq!(
        state_name("_default_Hover_Disabled"),
        named("Hover Disabled")
    );
    assert_eq!(
        state_name("_default_Hover_Down_Selected"),
        named("Hover Down Selected")
    );
    assert_eq!(state_name("_default_Review"), named("Review"));
    assert_eq!(state_name("_default_Drop Correct"), named("Drop Correct"));
    assert_eq!(state_name("Glowing"), named("Glowing"));
    assert_eq!(state_name("_default_Hidden"), StateName::Skip);
    assert_eq!(state_name(""), StateName::Skip);
    let long = format!("_default_{}", "x".repeat(100));
    assert_eq!(state_name(&long), named(&"x".repeat(64)));
}

#[test]
fn states_carry_their_text_fill_and_picture() {
    // A red box with text; hover turns it blue with other text, Hover_Disabled is custom.
    let mut hover_text = text_entry("btn", "Pressed", "\"Face\"");
    hover_text["linkId"] = json!("txt__default_Hover_btn");
    let btn = with(
        shape("btn", (0, 0, 200, 50), 1),
        "textLib",
        json!([text_entry("btn", "Press", "\"Face\""), hover_text]),
    );
    let btn = with(
        btn,
        "states",
        json!([
            { "kind": "state", "name": "_default_Hover",
              "data": { "vectorData": { "pr": { "l": "Lib", "i": 2 } } } },
            { "kind": "state", "name": "_default_Hover_Disabled",
              "data": { "vectorData": { "pr": { "l": "Lib", "i": 1 } } } },
            { "kind": "state", "name": "_default_Hover", "data": {} },
            { "kind": "state", "name": "_default", "data": {} }
        ]),
    );
    let svg = json!({ "kind": "svgimage", "id": "map", "xPos": 0, "yPos": 100, "width": 50,
        "height": 50, "data": { "imagedata": { "assetId": 1, "altText": "map" } },
        "states": [{ "kind": "state", "name": "_default_Selected",
                     "data": { "imagedata": { "assetId": 2 } } }] });
    let assets = vec![
        json!({ "kind": "asset", "id": 1, "url": "mobile/a.png" }),
        json!({ "kind": "asset", "id": 2, "url": "mobile/b.png" }),
    ];
    let i = run(
        slide(vec![btn, svg], vec![]),
        assets,
        rects(),
        vec![("mobile/a.png", png()), ("mobile/b.png", png())],
    );
    let objs = objects(&i);
    let b = by_id(&objs, "btn");
    let states = b["states"].as_array().unwrap();
    assert_eq!(states.len(), 2, "{states:#?}");
    assert_eq!(states[0]["name"], "hover");
    assert_eq!(states[0]["fill"], "#0000FF");
    assert_eq!(states[0]["text"], "Pressed");
    assert_eq!(states[1]["name"], "Hover Disabled");
    assert!(states[1].get("fill").is_none());
    assert!(states[1].get("text").is_none());
    let m = by_id(&objs, "map");
    let s = &m["states"][0];
    assert_eq!(s["name"], "selected");
    let src = s["src"].as_str().unwrap();
    assert_ne!(src, m["kind"]["src"].as_str().unwrap());
    assert!(i.media.iter().any(|(k, _)| k == src));
}

#[test]
fn an_object_whose_disabled_flag_starts_true_starts_disabled() {
    let o = with(
        shape("x", (0, 0, 100, 50), 1),
        "variables",
        json!([{ "kind": "variable", "name": "_disabled", "type": "boolean", "value": true }]),
    );
    let i = one_slide(vec![o], vec![]);
    let x = by_id(&objects(&i), "x").clone();
    assert_eq!(x["initial_state"], "disabled");
    assert_eq!(x["states"], json!([{ "name": "disabled" }]));
}

fn anim(id: &str, duration: u64, tweens: Value) -> Value {
    json!({ "kind": "animation", "id": id, "duration": duration, "tweens": tweens })
}

fn alpha() -> Value {
    json!({ "path": [{ "kind": "segment", "start": "0", "end": "100" }], "duration": 500,
            "easing": "linear", "easingdir": "easein" })
}

fn moved(dx: i64, dy: i64) -> Value {
    json!({ "relativerotation": false, "relativestartpoint": false, "path": [{ "kind": "segment",
        "type": "line",
        "anchora": { "x": "$RawXPos", "y": "$RawYPos", "dx": dx.to_string(), "dy": dy.to_string() },
        "anchorb": { "x": "$RawXPos", "y": "$RawYPos", "dx": "0", "dy": "0" } }],
        "duration": 500, "easing": "cubic", "easingdir": "easeout" })
}

fn absolute_path() -> Value {
    json!({ "path": [{ "kind": "segment", "type": "line",
        "anchora": { "x": "86.5", "y": "377", "dx": "0", "dy": "0" },
        "anchorb": { "x": "86", "y": "252", "dx": "0", "dy": "0" } }], "duration": 1000 })
}

fn scale() -> Value {
    json!({ "path": [{ "kind": "segment", "startx": "$ScaleX", "dsx": "-90", "endx": "100" }] })
}

fn animated(id: &str, y: i64, animations: Value) -> Value {
    with(shape(id, (0, y, 100, 40), 1), "animations", animations)
}

#[test]
fn entrances_and_exits_are_read_from_their_tweens() {
    let objs = vec![
        animated(
            "fade",
            0,
            json!([anim("Entrance", 400, json!([{ "alpha": alpha() }]))]),
        ),
        animated(
            "fly",
            50,
            json!([anim(
                "Entrance",
                500,
                json!([{ "alpha": alpha() }, { "position": moved(0, 214) }])
            )]),
        ),
        animated(
            "grow",
            100,
            json!([anim("Entrance", 1250, json!([{ "scale": scale() }]))]),
        ),
        animated(
            "spin",
            150,
            json!([anim(
                "Entrance",
                1000,
                json!([{ "rotation": { "path": [{ "kind": "segment",
                "start": "0", "dstart": "$Rotation", "end": "$Rotation", "dend": "180" }] },
                "scale": scale() }])
            )]),
        ),
        animated(
            "wipe",
            200,
            json!([anim(
                "Entrance",
                750,
                json!([{ "mask": { "type": "wipe", "settings": [
                { "kind": "setting", "name": "direction", "value": "fromleft" }] } }])
            )]),
        ),
        animated(
            "box",
            250,
            json!([anim(
                "Entrance",
                500,
                json!([{ "mask": { "type": "box", "settings": [
                { "kind": "setting", "name": "direction", "value": "out" }] } },
                { "position": absolute_path() }])
            )]),
        ),
        animated(
            "odd",
            300,
            json!([anim(
                "Entrance",
                500,
                json!([{ "mask": { "type": "star" } }])
            )]),
        ),
        animated(
            "out",
            350,
            json!([anim(
                "Exit",
                600,
                json!([{ "position": {
                "path": [{ "kind": "segment", "type": "line",
                    "anchora": { "x": "$RawXPos", "y": "$RawYPos", "dx": "0", "dy": "0" },
                    "anchorb": { "x": "$RawXPos", "y": "$RawYPos", "dx": "-300", "dy": "0" } }] } }])
            )]),
        ),
    ];
    let mut shows: Vec<Value> = ["fade", "fly", "grow", "spin", "wipe", "box", "odd"]
        .iter()
        .map(|id| show_custom(id, "Entrance"))
        .collect();
    shows.push(show("out"));
    let events = vec![
        tick(0, Value::Array(shows)),
        tick(3000, json!([hide_custom("out", "Exit")])),
    ];
    let i = one_slide(objs, events);
    let o = objects(&i);
    let entrance = |id: &str| by_id(&o, id)["entrance"].clone();
    assert_eq!(
        entrance("fade"),
        json!({ "effect": { "type": "fade" }, "duration_ms": 400, "easing": "linear" })
    );
    assert_eq!(
        entrance("fly"),
        json!({ "effect": { "type": "fly_in", "from": "bottom" }, "duration_ms": 500, "easing": "ease_out" })
    );
    assert_eq!(entrance("grow")["effect"], json!({ "type": "grow" }));
    assert_eq!(entrance("grow")["duration_ms"], 1250);
    assert_eq!(
        entrance("spin")["effect"],
        json!({ "type": "spin_grow", "turn": 180 })
    );
    assert_eq!(
        entrance("wipe")["effect"],
        json!({ "type": "wipe", "from": "left" })
    );
    assert_eq!(
        entrance("box")["effect"],
        json!({ "type": "shape", "shape": "box", "inout": "out" })
    );
    assert_eq!(entrance("odd")["effect"], json!({ "type": "fade" }));
    let out = by_id(&o, "out");
    assert_eq!(
        out["exit"]["effect"],
        json!({ "type": "fly_in", "from": "left" })
    );
    // The exit starts at the hide tick and the object is gone when it ends.
    assert_eq!(out["timing"], json!({ "start_ms": 0, "end_ms": 3600 }));
    let n = notes(&i);
    assert!(
        n.iter().any(|t| t.contains(
            "Left out: 1 entrance and exit effects CourseCraft has no match for (played as a fade)."
        )),
        "{n:#?}"
    );
    assert!(
        n.iter().any(|t| t.contains("Left out: 1 motion paths.")),
        "{n:#?}"
    );
}

#[test]
fn motion_paths_are_noted() {
    let o = animated(
        "m",
        0,
        json!([
            anim(
                "5d3sqeSFG8o",
                1000,
                json!([{ "position": absolute_path() }])
            ),
            anim(
                "6aaaaaaaaaa",
                1000,
                json!([{ "position": absolute_path() }])
            ),
            anim(
                "Entrance",
                1000,
                json!([{ "alpha": alpha() }, { "position": absolute_path() }])
            )
        ]),
    );
    let i = one_slide(
        vec![o],
        vec![tick(0, json!([show_custom("m", "Entrance")]))],
    );
    let objs = objects(&i);
    assert_eq!(
        by_id(&objs, "m")["entrance"]["effect"],
        json!({ "type": "fade" })
    );
    let n = notes(&i);
    assert!(
        n.iter().any(|t| t.contains("Left out: 2 motion paths.")),
        "{n:#?}"
    );
}

#[test]
fn a_group_entrance_goes_on_its_group_record() {
    let g = with(
        group(
            "objgroup",
            "g",
            vec![
                shape("c", (0, 0, 100, 50), 1),
                shape("d", (0, 60, 100, 50), 1),
            ],
        ),
        "animations",
        json!([anim("Entrance", 500, json!([{ "alpha": alpha() }]))]),
    );
    let i = one_slide(
        vec![g],
        vec![tick(500, json!([show_custom("g", "Entrance")]))],
    );
    let s = first_slide(&i);
    assert_eq!(
        s["groups"],
        json!([{ "id": "g", "entrance": { "effect": { "type": "fade" }, "duration_ms": 500, "easing": "linear" } }])
    );
    let objs = objects(&i);
    assert!(by_id(&objs, "c").get("entrance").is_none());
    assert_eq!(by_id(&objs, "c")["timing"], json!({ "start_ms": 500 }));
}

#[test]
fn a_state_group_becomes_an_interactive_group_whose_members_show_by_state() {
    // The button face (sharing the group's id), an icon for the normal state and one for hover.
    let face = with(
        shape("sg", (0, 0, 200, 50), 1),
        "states",
        json!([{ "kind": "state", "name": "_default_Hover",
                 "data": { "vectorData": { "pr": { "l": "Lib", "i": 2 } } } }]),
    );
    let idle = shape("idle", (150, 10, 30, 30), 1);
    let lit = shape("lit", (150, 10, 30, 30), 2);
    let rule = |flag: &str, value: Value, target: &str| {
        json!({ "kind": "if_action", "condition": { "statement": { "kind": "and", "statements": [
            { "kind": "compare", "operator": "eq", "valuea": flag, "typea": "var", "valueb": value },
            { "kind": "compare", "operator": "eq", "valuea": "sg.$OnStage", "typea": "property", "valueb": true } ] } },
          "thenActions": [show(target)], "elseActions": [hide(target)] })
    };
    let g = json!({ "kind": "stategroup", "id": "sg", "xPos": 10, "yPos": 10, "width": 200, "height": 50,
        "actionstates": [{ "kind": "state", "name": "_default" }, { "kind": "state", "name": "_default_Hover" }],
        "actionGroups": { "ActGrpSetStatesFinal": { "kind": "actiongroup", "actions": [
            rule("#_hover", json!(true), "lit"), rule("#_state", json!("_default"), "idle") ] } },
        "objects": [face, idle, lit] });
    let i = one_slide(vec![g], vec![tick(0, json!([show("sg")]))]);
    let s = first_slide(&i);
    assert_eq!(s["groups"], json!([{ "id": "sg", "interactive": true }]));
    let objs = objects(&i);
    let lit = by_id(&objs, "lit");
    assert_eq!(lit["opacity"], 0.0);
    assert_eq!(lit["states"], json!([{ "name": "hover", "opacity": 1.0 }]));
    let idle = by_id(&objs, "idle");
    assert!(idle.get("opacity").is_none());
    assert_eq!(idle["states"], json!([{ "name": "hover", "opacity": 0.0 }]));
    // No member starts hidden: the rules are state machinery, not triggers.
    assert!(objs.iter().all(|o| o["initial_state"] == "normal"));
    let face = objs
        .iter()
        .find(|o| o["group"] == "sg" && o["states"][0]["fill"] == "#0000FF");
    assert!(face.is_some(), "{objs:#?}");
}
