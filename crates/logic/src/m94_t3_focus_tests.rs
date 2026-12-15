//! M94 T3: Focusability tests for DoubleClick and ClickOutside in `coursecraft-logic`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::Course;
use serde_json::json;

use crate::{Input, Player};

#[test]
fn m94_t3_click_outside_does_not_make_shape_focusable() {
    let course: Course = serde_json::from_value(json!({
        "schema_version": coursecraft_course::SCHEMA_VERSION,
        "id": "m94-t3-focus",
        "title": "M94 T3 Focus",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "panel",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#225588" },
                        "frame": { "x": 100, "y": 100, "w": 300, "h": 200 }
                    },
                    {
                        "id": "card",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                        "frame": { "x": 450, "y": 100, "w": 200, "h": 120 }
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "click_outside", "object": "panel" },
                        "action": { "action": "complete_course", "status": "completed" }
                    },
                    {
                        "when": { "event": "double_click", "object": "card" },
                        "action": { "action": "complete_course", "status": "completed" }
                    }
                ]
            }]
        }]
    }))
    .unwrap();

    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);
    let focusable = player.keyboard_objects();
    assert!(
        !focusable.iter().any(|id| id == "panel"),
        "plain shape with only ClickOutside trigger must not be a keyboard Tab stop: {focusable:?}"
    );
    assert!(
        focusable.iter().any(|id| id == "card"),
        "plain shape with DoubleClick trigger should be a keyboard Tab stop: {focusable:?}"
    );
}
