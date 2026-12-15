//! Object state authoring command tests (M96 T2).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{Color, MAX_STATES_PER_OBJECT, StateDef, default_button_states};
use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

#[test]
fn m96_t2_object_add_explicit_states_preserved() {
    let mut s = Session::blank("States");

    // 1. Omitting `states` keeps `states` empty.
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "btn-omitted",
            "kind": { "type": "button", "label": "Omitted" },
            "frame": { "x": 40.0, "y": 40.0, "w": 160.0, "h": 48.0 }
        }),
    );
    let omitted = s
        .course
        .slide("slide1")
        .unwrap()
        .object("btn-omitted")
        .unwrap()
        .0;
    assert!(omitted.states.is_empty());

    // 2. Explicit empty `states: []` keeps `states` empty.
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "btn-empty",
            "kind": { "type": "button", "label": "Empty" },
            "frame": { "x": 40.0, "y": 110.0, "w": 160.0, "h": 48.0 },
            "states": []
        }),
    );
    let empty = s
        .course
        .slide("slide1")
        .unwrap()
        .object("btn-empty")
        .unwrap()
        .0;
    assert!(empty.states.is_empty());

    // 3. Explicit custom/default states are stored verbatim (with whitespace trimmed).
    let expected = default_button_states(&s.course.theme, &Color("#2F6FEB".to_owned()));
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "btn-with-states",
            "kind": { "type": "button", "label": "Go", "fill": "#2F6FEB" },
            "frame": { "x": 40.0, "y": 180.0, "w": 160.0, "h": 48.0 },
            "states": expected
        }),
    );
    let with_states = s
        .course
        .slide("slide1")
        .unwrap()
        .object("btn-with-states")
        .unwrap()
        .0;
    assert_eq!(with_states.states, expected);

    // 4. Trimmed name normalization works.
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "btn-trimmed",
            "kind": { "type": "button", "label": "Trim" },
            "frame": { "x": 40.0, "y": 250.0, "w": 160.0, "h": 48.0 },
            "states": [{ "name": "  hover  ", "fill": "#4488FF" }]
        }),
    );
    let trimmed = s
        .course
        .slide("slide1")
        .unwrap()
        .object("btn-trimmed")
        .unwrap()
        .0;
    assert_eq!(trimmed.states.len(), 1);
    assert_eq!(trimmed.states[0].name, "hover");

    // 5. Reserved, empty, duplicate, and invalid state definitions are rejected.
    for bad_states in [
        json!([{ "name": "normal" }]),
        json!([{ "name": "hidden" }]),
        json!([{ "name": "   " }]),
        json!([{ "name": "hover" }, { "name": " hover " }]),
        json!([{ "name": "hover", "fill": "not-a-hex" }]),
    ] {
        let err = s
            .execute(
                "object.add",
                &json!({
                    "slide": "slide1",
                    "kind": { "type": "button", "label": "Bad" },
                    "frame": { "x": 40.0, "y": 320.0, "w": 160.0, "h": 48.0 },
                    "states": bad_states
                }),
            )
            .unwrap_err();
        assert!(!err.to_string().is_empty());
    }

    // 6. Exceeding MAX_STATES_PER_OBJECT is rejected.
    let too_many: Vec<StateDef> = (0..=MAX_STATES_PER_OBJECT)
        .map(|i| StateDef {
            name: format!("s{i}"),
            ..StateDef::default()
        })
        .collect();
    let err = s
        .execute(
            "object.add",
            &json!({
                "slide": "slide1",
                "kind": { "type": "button", "label": "TooMany" },
                "frame": { "x": 40.0, "y": 390.0, "w": 160.0, "h": 48.0 },
                "states": too_many
            }),
        )
        .unwrap_err();
    assert!(err.to_string().contains(&MAX_STATES_PER_OBJECT.to_string()));
}

#[test]
fn m96_t3_set_button_set_adds_selected_state_and_undoes_in_one_step() {
    let mut s = Session::blank("ButtonSet");
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "btn-plain",
            "kind": { "type": "button", "label": "Plain" },
            "frame": { "x": 40.0, "y": 40.0, "w": 160.0, "h": 48.0 }
        }),
    );
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "btn-custom",
            "kind": { "type": "button", "label": "Custom" },
            "frame": { "x": 40.0, "y": 110.0, "w": 160.0, "h": 48.0 },
            "states": [{ "name": "selected", "fill": "#112233" }]
        }),
    );

    let undo = s.undo_len();
    let out = ok(
        &mut s,
        "object.set_button_set",
        json!({
            "slide": "slide1",
            "objects": ["btn-plain", "btn-custom"],
            "button_set": "tabs"
        }),
    );
    assert_eq!(out["changed"], 2);
    assert_eq!(out["added_selected"], 1);
    assert_eq!(s.undo_len(), undo + 1);

    let slide = s.course.slide("slide1").unwrap();
    let plain = slide.object("btn-plain").unwrap().0;
    assert_eq!(plain.button_set.as_deref(), Some("tabs"));
    let expected_selected =
        coursecraft_course::default_selected_state(&s.course.theme, &plain.kind);
    assert_eq!(plain.states, vec![expected_selected]);

    let custom = slide.object("btn-custom").unwrap().0;
    assert_eq!(custom.button_set.as_deref(), Some("tabs"));
    assert_eq!(custom.states.len(), 1);
    assert_eq!(
        custom.states[0].fill.as_ref().map(|c| c.0.as_str()),
        Some("#112233")
    );

    ok(&mut s, "edit.undo", json!({}));
    let slide = s.course.slide("slide1").unwrap();
    let plain = slide.object("btn-plain").unwrap().0;
    assert_eq!(plain.button_set, None);
    assert!(plain.states.is_empty());
    let custom = slide.object("btn-custom").unwrap().0;
    assert_eq!(custom.button_set, None);
    assert_eq!(custom.states.len(), 1);
}

#[test]
fn m96_t3_removing_from_button_set_keeps_selected_state() {
    let mut s = Session::blank("ButtonSetRemove");
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "btn",
            "kind": { "type": "button", "label": "Tab" },
            "frame": { "x": 40.0, "y": 40.0, "w": 160.0, "h": 48.0 }
        }),
    );
    ok(
        &mut s,
        "object.set_button_set",
        json!({ "slide": "slide1", "object": "btn", "button_set": "tabs" }),
    );
    assert!(
        s.course
            .slide("slide1")
            .unwrap()
            .object("btn")
            .unwrap()
            .0
            .states
            .iter()
            .any(|st| st.name == "selected")
    );

    let out = ok(
        &mut s,
        "object.set_button_set",
        json!({ "slide": "slide1", "object": "btn", "button_set": null }),
    );
    assert_eq!(out["changed"], 1);
    let btn = s.course.slide("slide1").unwrap().object("btn").unwrap().0;
    assert_eq!(btn.button_set, None);
    assert!(btn.states.iter().any(|st| st.name == "selected"));
}

#[test]
fn m96_t3_set_button_set_idempotent_when_already_in_set_with_selected() {
    let mut s = Session::blank("ButtonSetIdempotent");
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "btn",
            "kind": { "type": "button", "label": "Tab" },
            "frame": { "x": 40.0, "y": 40.0, "w": 160.0, "h": 48.0 }
        }),
    );
    ok(
        &mut s,
        "object.set_button_set",
        json!({ "slide": "slide1", "object": "btn", "button_set": "tabs" }),
    );
    let undo = s.undo_len();
    let out = ok(
        &mut s,
        "object.set_button_set",
        json!({ "slide": "slide1", "object": "btn", "button_set": "tabs" }),
    );
    assert_eq!(out["changed"], 0);
    assert_eq!(out["added_selected"], 0);
    assert_eq!(s.undo_len(), undo);
}
