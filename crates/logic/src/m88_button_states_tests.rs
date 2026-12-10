//! M88 T6: the built-in button states at play time (`docs/spec/triggers.md` > Built-in states
//! after a click): `selected` toggles, `visited` sticks, `disabled` swallows the click, `hidden`
//! warns, a `change_state` goes to every state and back to `normal`, and a slide reset returns
//! the button to its `initial_state`.

use coursecraft_course::{Course, Value};
use serde_json::{Value as Json, json};

use crate::{Effect, Input, Player};

fn click(o: &str) -> Input {
    Input::Click { object: o.into() }
}

fn button(id: &str, x: u32, states: &[&str], initial: &str) -> Json {
    let states: Vec<Json> = states
        .iter()
        .map(|name| json!({ "name": name, "fill": "#112233", "outline": { "color": "#FFAA00", "width": 3 } }))
        .collect();
    json!({
        "id": id, "kind": { "type": "button", "label": id, "fill": "#2F6FEB",
            "outline": { "color": "#000000", "width": 2 } },
        "frame": { "x": x, "y": 10, "w": 80, "h": 30 },
        "states": states, "initial_state": initial
    })
}

fn course(revisit: &str) -> Course {
    let click_var = |obj: &str| {
        json!({ "when": { "event": "click", "object": obj },
            "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1 } })
    };
    let go = |obj: &str, state: &str| {
        json!({ "when": { "event": "click", "object": obj },
            "action": { "action": "change_state", "object": "all", "state": state } })
    };
    let c = json!({
        "schema_version": 1, "id": "m88t6", "title": "T6",
        "variables": [{ "name": "hits", "value": 0 }],
        "scenes": [{ "id": "sc", "title": "Scene", "slides": [
            { "id": "s1", "title": "One", "revisit": revisit, "objects": [
                button("sel", 10, &["hover", "down", "selected", "visited", "disabled"], "normal"),
                button("vis", 100, &["visited"], "normal"),
                button("off", 190, &["disabled"], "disabled"),
                button("all", 280, &["selected", "visited", "disabled"], "normal"),
                button("to_sel", 370, &[], "normal"),
                button("to_vis", 460, &[], "normal"),
                button("to_dis", 550, &[], "normal"),
                button("to_hid", 640, &[], "normal"),
                button("to_norm", 730, &[], "normal"),
                button("next", 820, &[], "normal"),
                button("starts_selected", 910, &["selected"], "selected"),
            ], "triggers": [
                click_var("off"),
                go("to_sel", "selected"), go("to_vis", "visited"), go("to_dis", "disabled"),
                go("to_hid", "hidden"), go("to_norm", "normal"),
                { "when": { "event": "click", "object": "next" },
                  "action": { "action": "jump_to_slide", "target": { "id": "s2" } } }
            ] },
            { "id": "s2", "title": "Two", "objects": [button("back", 10, &[], "normal")],
              "triggers": [{ "when": { "event": "click", "object": "back" },
                "action": { "action": "jump_to_slide", "target": { "id": "s1" } } }] }
        ] }]
    });
    Course::from_json(&c.to_string()).expect("valid course")
}

fn started(c: &Course) -> Player<'_> {
    let mut p = Player::new(c).expect("player");
    p.handle(&Input::Start);
    p
}

fn warned(fx: &[Effect]) -> bool {
    fx.iter().any(|e| matches!(e, Effect::Warning { .. }))
}

#[test]
fn selected_toggles_on_each_click() {
    let c = course("auto");
    let mut p = started(&c);
    assert_eq!(p.object_state("sel"), Some("normal"));
    p.handle(&click("sel"));
    assert_eq!(p.object_state("sel"), Some("selected"));
    p.handle(&click("sel"));
    assert_eq!(p.object_state("sel"), Some("normal"));
}

#[test]
fn visited_sticks_after_the_first_click() {
    let c = course("auto");
    let mut p = started(&c);
    p.handle(&click("vis"));
    assert_eq!(p.object_state("vis"), Some("visited"));
    let fx = p.handle(&click("vis"));
    assert_eq!(p.object_state("vis"), Some("visited"));
    assert!(!fx.iter().any(|e| matches!(e, Effect::StateChanged { .. })));
}

#[test]
fn a_disabled_button_swallows_the_click_silently() {
    let c = course("auto");
    let mut p = started(&c);
    assert_eq!(p.object_state("off"), Some("disabled"));
    let fx = p.handle(&click("off"));
    assert!(fx.is_empty(), "{fx:?}");
    assert_eq!(p.variable("hits"), Some(&Value::Number(0.0)));
    assert_eq!(p.object_state("off"), Some("disabled"));
}

#[test]
fn change_state_reaches_every_state_and_back_to_normal() {
    let c = course("auto");
    let mut p = started(&c);
    for (trigger, expected) in [
        ("to_sel", "selected"),
        ("to_vis", "visited"),
        ("to_dis", "disabled"),
    ] {
        p.handle(&click(trigger));
        assert_eq!(p.object_state("all"), Some(expected), "{trigger}");
        p.handle(&click("to_norm"));
        assert_eq!(p.object_state("all"), Some("normal"), "{trigger} reset");
    }
}

#[test]
fn a_hidden_button_warns_on_click_and_returns_to_normal() {
    let c = course("auto");
    let mut p = started(&c);
    p.handle(&click("to_hid"));
    assert_eq!(p.object_state("all"), Some("hidden"));
    assert!(warned(&p.handle(&click("all"))));
    p.handle(&click("to_norm"));
    assert_eq!(p.object_state("all"), Some("normal"));
    assert!(!warned(&p.handle(&click("all"))));
    assert_eq!(p.object_state("all"), Some("selected"));
}

#[test]
fn a_slide_reset_returns_each_button_to_its_initial_state() {
    let c = course("reset");
    let mut p = started(&c);
    assert_eq!(p.object_state("starts_selected"), Some("selected"));
    p.handle(&click("sel"));
    p.handle(&click("vis"));
    p.handle(&click("starts_selected"));
    assert_eq!(p.object_state("starts_selected"), Some("normal"));
    p.handle(&click("next"));
    p.handle(&click("back"));
    assert_eq!(p.object_state("sel"), Some("normal"));
    assert_eq!(p.object_state("vis"), Some("normal"));
    assert_eq!(p.object_state("off"), Some("disabled"));
    assert_eq!(p.object_state("starts_selected"), Some("selected"));
}

#[test]
fn without_a_reset_the_states_survive_a_revisit() {
    let c = course("auto");
    let mut p = started(&c);
    p.handle(&click("sel"));
    p.handle(&click("next"));
    p.handle(&click("back"));
    assert_eq!(p.object_state("sel"), Some("selected"));
}
