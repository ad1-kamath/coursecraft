//! M98 s3: Regression tests for M13 and L5 in `coursecraft-logic`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{Course, Value};
use serde_json::{Value as Json, json};

use crate::{Effect, Input, Player};

fn course_from(raw: Json) -> Course {
    Course::from_json(&raw.to_string()).expect("valid course")
}

fn started(course: &Course) -> Player<'_> {
    let mut p = Player::new(course).expect("player");
    p.handle(&Input::Start);
    p
}

#[test]
fn m98_m13_hidden_base_drop_target_rejected_in_question_drag_drop() {
    let c = course_from(json!({
        "schema_version": 1,
        "id": "m98-m13",
        "title": "M13",
        "variables": [{ "name": "dropped_count", "value": 0 }],
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Drag",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "i1",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                        "frame": { "x": 40.0, "y": 40.0, "w": 80.0, "h": 40.0 }
                    },
                    {
                        "id": "t1",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
                        "frame": { "x": 300.0, "y": 40.0, "w": 120.0, "h": 80.0 }
                    }
                ],
                "question": {
                    "kind": "drag_drop",
                    "prompt": "Drag i1 to t1",
                    "choices": [],
                    "drag_items": [{ "item": "i1", "target": "t1" }],
                    "drop_targets": ["t1"]
                },
                "layers": [{
                    "id": "l1",
                    "name": "Hider",
                    "duration_ms": 5000,
                    "hidden_base_objects": ["t1"]
                }],
                "triggers": [
                    {
                        "when": { "event": "timeline_starts" },
                        "action": { "action": "show_layer", "layer": "l1" }
                    },
                    {
                        "when": { "event": "dropped_on", "object": "i1", "target": "t1" },
                        "action": { "action": "set_variable", "variable": "dropped_count", "op": "add", "value": 1 }
                    }
                ]
            }]
        }]
    }));
    let mut p = started(&c);
    assert!(p.base_object_hidden("t1"));

    let effects = p.handle(&Input::DragDropped {
        item: "i1".to_owned(),
        target: Some("t1".to_owned()),
        x: 310.0,
        y: 50.0,
    });

    assert!(
        !effects.iter().any(|e| matches!(
            e,
            Effect::ItemDropped { target: Some(t), .. } if t == "t1"
        )),
        "hidden base target must not accept a drop: {effects:?}"
    );
    assert!(
        effects.iter().any(|e| matches!(
            e,
            Effect::ItemDropped { item, target: None, .. } if item == "i1"
        )),
        "item should be sent home when target is hidden: {effects:?}"
    );
    assert_eq!(p.variable("dropped_count"), Some(&Value::Number(0.0)));
}

#[test]
fn m98_l5_base_object_hidden_false_for_non_base_and_unknown_ids() {
    let c = course_from(json!({
        "schema_version": 1,
        "id": "m98-l5",
        "title": "L5",
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "base-obj",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                        "frame": { "x": 10.0, "y": 10.0, "w": 80.0, "h": 40.0 }
                    }
                ],
                "layers": [
                    {
                        "id": "l1",
                        "name": "L1",
                        "duration_ms": 5000,
                        "hidden_base_objects": ["base-obj", "lo1", "l2", "missing-id"]
                    },
                    {
                        "id": "l2",
                        "name": "L2",
                        "duration_ms": 5000,
                        "objects": [{
                            "id": "lo1",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#445566" },
                            "frame": { "x": 100.0, "y": 10.0, "w": 80.0, "h": 40.0 }
                        }]
                    }
                ],
                "triggers": [{
                    "when": { "event": "timeline_starts" },
                    "action": { "action": "show_layer", "layer": "l1" }
                }]
            }]
        }]
    }));
    let p = started(&c);
    assert!(p.base_object_hidden("base-obj"));
    assert!(!p.base_object_hidden("lo1"));
    assert!(!p.base_object_hidden("l2"));
    assert!(!p.base_object_hidden("missing-id"));
}
