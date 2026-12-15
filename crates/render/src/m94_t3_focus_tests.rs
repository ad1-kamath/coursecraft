//! M94 T3: Focus order candidate tests for DoubleClick and ClickOutside in `coursecraft-render`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::Slide;
use serde_json::json;

use crate::focus::focus_order_candidates;

#[test]
fn m94_t3_click_outside_excluded_from_focus_order_candidates() {
    let slide: Slide = serde_json::from_value(json!({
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
    }))
    .unwrap();

    let candidates = focus_order_candidates(&slide);
    assert!(
        !candidates.iter().any(|c| c.id == "panel"),
        "plain shape with only ClickOutside trigger must not be in focus_order_candidates: {candidates:?}"
    );
    assert!(
        candidates.iter().any(|c| c.id == "card"),
        "plain shape with DoubleClick trigger should be in focus_order_candidates: {candidates:?}"
    );
}
