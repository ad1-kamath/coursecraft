//! M98 s1: Regression tests for H1, M6, M7, M10, L4 in `coursecraft-logic`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{Course, Value};
use serde_json::{Value as Json, json};

use crate::{Input, Player};

fn course_from(raw: Json) -> Course {
    Course::from_json(&raw.to_string()).expect("valid course")
}

fn started(course: &Course) -> Player<'_> {
    let mut p = Player::new(course).expect("player");
    p.handle(&Input::Start);
    p
}

fn shape(id: &str, states: &[&str]) -> Json {
    let state_defs: Vec<Json> = states
        .iter()
        .map(|name| json!({ "name": name, "fill": "#336699" }))
        .collect();
    json!({
        "id": id,
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#CCCCCC" },
        "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 40.0 },
        "states": state_defs
    })
}

#[test]
fn m98_h1_click_outside_ignores_base_when_dialog_close_hides_dialog() {
    let c = course_from(json!({
        "schema_version": 1,
        "id": "m98-h1",
        "title": "H1",
        "variables": [
            { "name": "base_outside", "value": 0 },
            { "name": "dlg_outside", "value": 0 }
        ],
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [
                    shape("base_panel", &[]),
                    shape("open_dlg", &[])
                ],
                "layers": [{
                    "id": "dlg",
                    "name": "Dialog",
                    "presentation": "dialog",
                    "objects": [
                        shape("dlg_panel", &[]),
                        shape("close_dlg", &[])
                    ],
                    "triggers": [
                        {
                            "when": { "event": "click", "object": "close_dlg" },
                            "action": { "action": "hide_layer", "layer": "dlg" }
                        },
                        {
                            "when": { "event": "click_outside", "object": "dlg_panel" },
                            "action": { "action": "set_variable", "variable": "dlg_outside", "op": "add", "value": 1 }
                        }
                    ]
                }],
                "triggers": [
                    {
                        "when": { "event": "click", "object": "open_dlg" },
                        "action": { "action": "show_layer", "layer": "dlg" }
                    },
                    {
                        "when": { "event": "click_outside", "object": "base_panel" },
                        "action": { "action": "set_variable", "variable": "base_outside", "op": "add", "value": 1 }
                    }
                ]
            }]
        }]
    }));
    let mut p = started(&c);

    // Clicking open_dlg opens the dialog: post-click modality blocks base click_outside.
    p.handle(&Input::Click {
        object: "open_dlg".into(),
    });
    assert_eq!(p.variable("base_outside"), Some(&Value::Number(0.0)));
    assert_eq!(p.variable("dlg_outside"), Some(&Value::Number(0.0)));

    // Clicking close_dlg inside the dialog hides the dialog, and pre-click modality
    // must still block base_panel's click_outside.
    p.handle(&Input::Click {
        object: "close_dlg".into(),
    });
    assert_eq!(p.variable("base_outside"), Some(&Value::Number(0.0)));
}

#[test]
fn m98_h1_click_outside_ignores_base_when_prevent_base_clicks_layer_hides() {
    let c = course_from(json!({
        "schema_version": 1,
        "id": "m98-h1-pbc",
        "title": "H1 prevent_base_clicks",
        "variables": [{ "name": "base_outside", "value": 0 }],
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [shape("base_panel", &[])],
                "layers": [{
                    "id": "modal",
                    "name": "Modal",
                    "prevent_base_clicks": true,
                    "objects": [shape("close_modal", &[])],
                    "triggers": [{
                        "when": { "event": "click", "object": "close_modal" },
                        "action": { "action": "hide_layer", "layer": "modal" }
                    }]
                }],
                "triggers": [
                    {
                        "when": { "event": "timeline_starts" },
                        "action": { "action": "show_layer", "layer": "modal" }
                    },
                    {
                        "when": { "event": "click_outside", "object": "base_panel" },
                        "action": { "action": "set_variable", "variable": "base_outside", "op": "add", "value": 1 }
                    }
                ]
            }]
        }]
    }));
    let mut p = started(&c);
    p.handle(&Input::Click {
        object: "close_modal".into(),
    });
    assert_eq!(p.variable("base_outside"), Some(&Value::Number(0.0)));
}

#[test]
fn m98_m6_hover_restore_nested_group_and_member_restores_original_state() {
    let mut m1 = shape("m1", &[]);
    m1["group"] = json!("g");
    let c = course_from(json!({
        "schema_version": 1,
        "id": "m98-m6",
        "title": "M6",
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [
                    m1,
                    shape("tip", &["gshown", "mshown"])
                ],
                "groups": [{
                    "id": "g",
                    "interactive": true
                }],
                "triggers": [
                    {
                        "when": { "event": "hover_start", "object": "g", "restore_on_end": true },
                        "action": { "action": "change_state", "object": "tip", "state": "gshown" }
                    },
                    {
                        "when": { "event": "hover_start", "object": "m1", "restore_on_end": true },
                        "action": { "action": "change_state", "object": "tip", "state": "mshown" }
                    }
                ]
            }]
        }]
    }));
    let mut p = started(&c);
    assert_eq!(p.object_state("tip"), Some("normal"));

    p.handle(&Input::HoverStart {
        object: "m1".into(),
    });
    assert_eq!(p.object_state("tip"), Some("mshown"));

    p.handle(&Input::HoverEnd {
        object: "m1".into(),
    });
    assert_eq!(p.object_state("tip"), Some("normal"));
}

#[test]
fn m98_m7_hover_restore_runs_when_hovered_object_becomes_disabled_or_blocked() {
    // 1. Disabled while hovered
    let c1 = course_from(json!({
        "schema_version": 1,
        "id": "m98-m7-disabled",
        "title": "M7 disabled",
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [
                    shape("btn", &["disabled"]),
                    shape("tip", &["shown"])
                ],
                "triggers": [
                    {
                        "when": { "event": "hover_start", "object": "btn", "restore_on_end": true },
                        "action": { "action": "change_state", "object": "tip", "state": "shown" }
                    },
                    {
                        "when": { "event": "hover_start", "object": "btn", "restore_on_end": false },
                        "action": { "action": "change_state", "object": "btn", "state": "disabled" }
                    }
                ]
            }]
        }]
    }));
    let mut p1 = started(&c1);
    p1.handle(&Input::HoverStart {
        object: "btn".into(),
    });
    assert_eq!(p1.object_state("tip"), Some("shown"));
    assert_eq!(p1.object_state("btn"), Some("disabled"));

    p1.handle(&Input::HoverEnd {
        object: "btn".into(),
    });
    assert_eq!(p1.object_state("tip"), Some("normal"));

    // 2. Covered by a dialog / prevent_base_clicks layer while hovered
    let c2 = course_from(json!({
        "schema_version": 1,
        "id": "m98-m7-modal",
        "title": "M7 modal",
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [
                    shape("btn", &[]),
                    shape("tip", &["shown"])
                ],
                "layers": [{
                    "id": "dlg",
                    "name": "Dialog",
                    "presentation": "dialog",
                    "objects": [shape("ok", &[])]
                }],
                "triggers": [
                    {
                        "when": { "event": "hover_start", "object": "btn", "restore_on_end": true },
                        "action": { "action": "change_state", "object": "tip", "state": "shown" }
                    },
                    {
                        "when": { "event": "click", "object": "btn" },
                        "action": { "action": "show_layer", "layer": "dlg" }
                    }
                ]
            }]
        }]
    }));
    let mut p2 = started(&c2);
    p2.handle(&Input::HoverStart {
        object: "btn".into(),
    });
    assert_eq!(p2.object_state("tip"), Some("shown"));
    p2.handle(&Input::Click {
        object: "btn".into(),
    });
    p2.handle(&Input::HoverEnd {
        object: "btn".into(),
    });
    assert_eq!(p2.object_state("tip"), Some("normal"));
}

#[test]
fn m98_m10_click_outside_fires_for_checkbox_and_question_controls() {
    // 1. Checkbox (SetInputValue)
    let c1 = course_from(json!({
        "schema_version": 1,
        "id": "m98-m10-cb",
        "title": "M10 checkbox",
        "variables": [
            { "name": "checked", "value": false },
            { "name": "outside", "value": 0 }
        ],
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [
                    shape("panel", &[]),
                    {
                        "id": "check",
                        "kind": { "type": "checkbox", "variable": "checked", "label": "Agree" },
                        "frame": { "x": 200.0, "y": 100.0, "w": 150.0, "h": 40.0 }
                    }
                ],
                "triggers": [{
                    "when": { "event": "click_outside", "object": "panel" },
                    "action": { "action": "set_variable", "variable": "outside", "op": "add", "value": 1 }
                }]
            }]
        }]
    }));
    let mut p1 = started(&c1);
    p1.handle(&Input::SetInputValue {
        object: "check".into(),
        value: Value::Bool(true),
    });
    assert_eq!(p1.variable("outside"), Some(&Value::Number(1.0)));

    // 2. Sequence question (SequenceMoved)
    let c2 = course_from(json!({
        "schema_version": 1,
        "id": "m98-m10-seq",
        "title": "M10 sequence",
        "variables": [{ "name": "outside", "value": 0 }],
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [shape("panel", &[])],
                "question": {
                    "kind": "sequence",
                    "prompt": "Order",
                    "choices": [
                        { "id": "a", "text": "First", "correct": false },
                        { "id": "b", "text": "Second", "correct": false }
                    ]
                },
                "triggers": [{
                    "when": { "event": "click_outside", "object": "panel" },
                    "action": { "action": "set_variable", "variable": "outside", "op": "add", "value": 1 }
                }]
            }]
        }]
    }));
    let mut p2 = started(&c2);
    p2.handle(&Input::SequenceMoved {
        choice: "a".into(),
        to: 1,
    });
    assert_eq!(p2.variable("outside"), Some(&Value::Number(1.0)));

    // 3. Matching question (MatchSelected)
    let c3 = course_from(json!({
        "schema_version": 1,
        "id": "m98-m10-match",
        "title": "M10 matching",
        "variables": [{ "name": "outside", "value": 0 }],
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [shape("panel", &[])],
                "question": {
                    "kind": "matching",
                    "prompt": "Match",
                    "choices": [],
                    "pairs": [
                        { "id": "p1", "left": "A", "right": "1" },
                        { "id": "p2", "left": "B", "right": "2" }
                    ]
                },
                "triggers": [{
                    "when": { "event": "click_outside", "object": "panel" },
                    "action": { "action": "set_variable", "variable": "outside", "op": "add", "value": 1 }
                }]
            }]
        }]
    }));
    let mut p3 = started(&c3);
    p3.handle(&Input::MatchSelected {
        left: "p1".into(),
        right: Some("p1".into()),
    });
    assert_eq!(p3.variable("outside"), Some(&Value::Number(1.0)));
}

#[test]
fn m98_l4_click_outside_not_fired_for_sibling_in_same_interactive_group() {
    let mut m1 = shape("m1", &[]);
    m1["group"] = json!("ig");
    let mut m2 = shape("m2", &[]);
    m2["group"] = json!("ig");

    let mut a1 = shape("a1", &[]);
    a1["group"] = json!("ag");
    let mut a2 = shape("a2", &[]);
    a2["group"] = json!("ag");

    let c = course_from(json!({
        "schema_version": 1,
        "id": "m98-l4",
        "title": "L4",
        "variables": [
            { "name": "ig_sib", "value": 0 },
            { "name": "ag_sib", "value": 0 }
        ],
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [m1, m2, a1, a2],
                "groups": [
                    { "id": "ig", "interactive": true },
                    { "id": "ag", "interactive": false }
                ],
                "triggers": [
                    {
                        "when": { "event": "click_outside", "object": "m2" },
                        "action": { "action": "set_variable", "variable": "ig_sib", "op": "add", "value": 1 }
                    },
                    {
                        "when": { "event": "click_outside", "object": "a2" },
                        "action": { "action": "set_variable", "variable": "ag_sib", "op": "add", "value": 1 }
                    }
                ]
            }]
        }]
    }));
    let mut p = started(&c);

    // Clicking m1 must NOT fire click_outside on sibling m2 in interactive group ig.
    p.handle(&Input::Click {
        object: "m1".into(),
    });
    assert_eq!(p.variable("ig_sib"), Some(&Value::Number(0.0)));
    assert_eq!(p.variable("ag_sib"), Some(&Value::Number(1.0)));

    // Clicking a1 in non-interactive authoring group ag DOES fire click_outside on a2.
    p.handle(&Input::Click {
        object: "a1".into(),
    });
    assert_eq!(p.variable("ag_sib"), Some(&Value::Number(2.0)));
}
