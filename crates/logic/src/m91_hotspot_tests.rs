//! Hotspot runtime logic tests: click/hover/states and keyboard focus/activation (M91 T1).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use coursecraft_course::{Course, Value};
use serde_json::{Value as Json, json};

use crate::{Input, Player};

fn hotspot_json(id: &str, initial_state: &str, decorative: bool) -> Json {
    json!({
        "id": id,
        "name": id,
        "kind": { "type": "hotspot", "shape": "oval", "label": "Hotspot" },
        "frame": { "x": 50.0, "y": 50.0, "w": 120.0, "h": 80.0 },
        "states": [
            { "name": "selected" },
            { "name": "visited" },
            { "name": "disabled" }
        ],
        "initial_state": initial_state,
        "decorative": decorative
    })
}

fn button_json(id: &str) -> Json {
    json!({
        "id": id,
        "name": id,
        "kind": { "type": "button", "label": "Button", "fill": "#2F6FEB" },
        "frame": { "x": 50.0, "y": 50.0, "w": 120.0, "h": 80.0 },
        "states": [
            { "name": "selected" },
            { "name": "visited" },
            { "name": "disabled" }
        ],
        "initial_state": "normal"
    })
}

fn course_with(objects: Vec<Json>, triggers: Vec<Json>, layers: Vec<Json>) -> Course {
    let raw = json!({
        "schema_version": 1,
        "id": "m91t1",
        "title": "Hotspot",
        "variables": [
            { "name": "log", "value": "" },
            { "name": "hover", "value": false },
            { "name": "key_fired", "value": false }
        ],
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "objects": objects,
                "layers": layers,
                "triggers": triggers
            }]
        }]
    });
    Course::from_json(&raw.to_string()).expect("valid course")
}

fn triggers_for(id: &str) -> Vec<Json> {
    vec![
        json!({
            "when": { "event": "click", "object": id },
            "action": { "action": "set_variable", "variable": "log", "op": "assign", "value": "clicked" }
        }),
        json!({
            "when": { "event": "hover_start", "object": id },
            "action": { "action": "set_variable", "variable": "hover", "op": "assign", "value": true }
        }),
    ]
}

#[test]
fn m91_t1_hotspot_click_hover_and_states_match_button() {
    let c_hs = course_with(
        vec![hotspot_json("hs1", "normal", false)],
        triggers_for("hs1"),
        Vec::new(),
    );
    let c_btn = course_with(vec![button_json("btn1")], triggers_for("btn1"), Vec::new());

    let mut p_hs = Player::new(&c_hs).unwrap();
    let mut p_btn = Player::new(&c_btn).unwrap();
    p_hs.handle(&Input::Start);
    p_btn.handle(&Input::Start);

    p_hs.handle(&Input::HoverStart {
        object: "hs1".into(),
    });
    p_btn.handle(&Input::HoverStart {
        object: "btn1".into(),
    });
    assert_eq!(p_hs.variable("hover"), Some(&Value::Bool(true)));
    assert_eq!(p_hs.variable("hover"), p_btn.variable("hover"));

    let fx_hs = p_hs.handle(&Input::Click {
        object: "hs1".into(),
    });
    let fx_btn = p_btn.handle(&Input::Click {
        object: "btn1".into(),
    });
    assert_eq!(p_hs.variable("log"), Some(&Value::Text("clicked".into())));
    assert_eq!(p_hs.variable("log"), p_btn.variable("log"));
    assert_eq!(p_hs.object_state("hs1"), p_btn.object_state("btn1"));
    assert_eq!(p_hs.object_state("hs1"), Some("selected"));
    assert_eq!(fx_hs.len(), fx_btn.len());

    // Second click toggles selected -> normal (and visited when only visited exists), matching Button.
    p_hs.handle(&Input::Click {
        object: "hs1".into(),
    });
    p_btn.handle(&Input::Click {
        object: "btn1".into(),
    });
    assert_eq!(p_hs.object_state("hs1"), p_btn.object_state("btn1"));

    // Disabled hotspot blocks click & hover.
    let c_dis = course_with(
        vec![hotspot_json("hs1", "disabled", false)],
        triggers_for("hs1"),
        Vec::new(),
    );
    let mut p_dis = Player::new(&c_dis).unwrap();
    p_dis.handle(&Input::Start);
    p_dis.handle(&Input::HoverStart {
        object: "hs1".into(),
    });
    p_dis.handle(&Input::Click {
        object: "hs1".into(),
    });
    assert_eq!(p_dis.variable("hover"), Some(&Value::Bool(false)));
    assert_eq!(p_dis.variable("log"), Some(&Value::Text(String::new())));

    // prevent_base_clicks blocks base hotspot.
    let c_modal = course_with(
        vec![hotspot_json("hs1", "normal", false)],
        vec![json!({
            "when": { "event": "timeline_starts" },
            "action": { "action": "show_layer", "layer": "l1" }
        })],
        vec![json!({
            "id": "l1",
            "name": "Modal",
            "prevent_base_clicks": true
        })],
    );
    let mut p_modal = Player::new(&c_modal).unwrap();
    p_modal.handle(&Input::Start);
    p_modal.handle(&Input::Click {
        object: "hs1".into(),
    });
    assert_eq!(p_modal.object_state("hs1"), Some("normal"));
}

#[test]
fn m91_t1_hotspot_keyboard_focus_and_activation() {
    let course = course_with(
        vec![
            hotspot_json("hs_dec", "normal", true),
            hotspot_json("hs_hid", "hidden", false),
            hotspot_json("hs_ok", "normal", false),
        ],
        vec![json!({
            "when": { "event": "key_pressed", "key": "space", "object": "hs_ok" },
            "action": { "action": "set_variable", "variable": "key_fired", "op": "assign", "value": true }
        })],
        Vec::new(),
    );
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);

    let kb = player.keyboard_objects();
    assert_eq!(kb, vec!["hs_ok".to_owned()]);

    // Space on focused hotspot is consumed for activation without firing key_pressed.
    player.handle(&Input::FocusChanged {
        object: Some("hs_ok".into()),
    });
    player.handle(&Input::KeyPressed {
        key: "space".into(),
    });
    assert_eq!(player.variable("key_fired"), Some(&Value::Bool(false)));
}
