//! M98 s3: Regression tests for M13 in `coursecraft-render`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::Course;
use coursecraft_logic::{Input, Player};
use egui::{Event, Key};
use serde_json::json;

use crate::focus::{ExternalFocus, FocusManager, FocusTarget};

fn update_focus(
    ctx: &egui::Context,
    focus: &mut FocusManager,
    player: &Player<'_>,
    events: Vec<Event>,
) -> Vec<Input> {
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(1280.0, 720.0),
        )),
        events,
        ..Default::default()
    };
    let mut inputs = Vec::new();
    let mut drawer = false;
    let out = ctx.run_ui(raw, |ui| {
        inputs = focus.update(ui, player, true, false, &mut drawer, None);
    });
    out.drop_without_applying_deltas();
    inputs
}

#[test]
fn m98_m13_keyboard_drag_skips_hidden_base_drop_target() {
    let course = Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "m98-m13-render",
            "title": "M13 Render",
            "scenes": [{
                "id": "sc",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Drag",
                    "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "item",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                            "frame": { "x": 40.0, "y": 40.0, "w": 60.0, "h": 40.0 }
                        },
                        {
                            "id": "t1",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
                            "frame": { "x": 200.0, "y": 40.0, "w": 80.0, "h": 60.0 }
                        },
                        {
                            "id": "t2",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#556677" },
                            "frame": { "x": 360.0, "y": 40.0, "w": 80.0, "h": 60.0 }
                        }
                    ],
                    "question": {
                        "kind": "drag_drop",
                        "prompt": "Drag item",
                        "choices": [],
                        "drag_items": [{ "item": "item", "target": "t2" }],
                        "drop_targets": ["t1", "t2"]
                    },
                    "layers": [{
                        "id": "l1",
                        "name": "Hider",
                        "duration_ms": 5000,
                        "hidden_base_objects": ["t1"]
                    }],
                    "triggers": [{
                        "when": { "event": "timeline_starts" },
                        "action": { "action": "show_layer", "layer": "l1" }
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    assert!(player.base_object_hidden("t1"));
    assert!(!player.base_object_hidden("t2"));

    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    let _ = update_focus(&ctx, &mut focus, &player, Vec::new());
    focus.external(ExternalFocus::Focused(FocusTarget::DragItem("item".into())));
    let _ = update_focus(&ctx, &mut focus, &player, Vec::new());

    focus.external(ExternalFocus::Key {
        key: Key::Space,
        shift: false,
    });
    let inputs = update_focus(&ctx, &mut focus, &player, Vec::new());
    assert_eq!(
        inputs,
        vec![Input::DragOver {
            item: "item".into(),
            target: Some("t2".into()),
        }]
    );
    assert_eq!(
        focus.drag_visual().and_then(|d| d.target),
        Some("t2".to_owned()),
        "hidden target t1 must be skipped in favour of live target t2"
    );

    // Cycling with ArrowRight must not offer hidden t1: with only t2 live,
    // ArrowRight moves to None (off-target) and then back to t2.
    focus.external(ExternalFocus::Key {
        key: Key::ArrowRight,
        shift: false,
    });
    let _ = update_focus(&ctx, &mut focus, &player, Vec::new());
    assert_eq!(
        focus.drag_visual().and_then(|d| d.target),
        None,
        "first ArrowRight should move to None (off-target), never hidden t1"
    );

    focus.external(ExternalFocus::Key {
        key: Key::ArrowRight,
        shift: false,
    });
    let _ = update_focus(&ctx, &mut focus, &player, Vec::new());
    assert_eq!(
        focus.drag_visual().and_then(|d| d.target),
        Some("t2".to_owned()),
        "second ArrowRight should wrap back to t2, never hidden t1"
    );
}
