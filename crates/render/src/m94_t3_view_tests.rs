//! M94 T3: DoubleClick, SlideBackgroundClick, dialog scrim, and cursor tests in `coursecraft-render`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{Course, Value};
use coursecraft_logic::{Input, Player};
use egui::{CursorIcon, Event, Modifiers, PointerButton};
use serde_json::json;

use crate::SlideView;

fn run_frame(
    ctx: &egui::Context,
    view: &mut SlideView,
    player: &Player<'_>,
    events: Vec<Event>,
    time_s: f64,
) -> (Vec<Input>, CursorIcon) {
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(1280.0, 720.0),
        )),
        time: Some(time_s),
        events,
        ..Default::default()
    };
    let mut inputs = Vec::new();
    let out = ctx.run_ui(raw, |ui| {
        inputs = view.show(ui, player, None);
    });
    let cursor = out.platform_output.cursor_icon;
    out.drop_without_applying_deltas();
    (inputs, cursor)
}

fn click_events(x: f32, y: f32) -> Vec<Event> {
    let pos = egui::pos2(x, y);
    vec![
        Event::PointerMoved(pos),
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ]
}

#[test]
fn m94_t3_view_double_click_emits_click_then_double_click_within_window_and_distance() {
    let course: Course = serde_json::from_value(json!({
        "schema_version": coursecraft_course::SCHEMA_VERSION,
        "id": "m94-t3-view-dc",
        "title": "View DC",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "duration_ms": 5000,
                "objects": [{
                    "id": "card",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#225588" },
                    "frame": { "x": 100, "y": 100, "w": 200, "h": 120 }
                }],
                "triggers": [{
                    "when": { "event": "double_click", "object": "card" },
                    "action": { "action": "complete_course", "status": "completed" }
                }]
            }]
        }]
    }))
    .unwrap();
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);

    let ctx = egui::Context::default();
    let mut view = SlideView::new();

    // First click at t=1.0s emits Click only.
    let (in1, _) = run_frame(&ctx, &mut view, &player, click_events(150.0, 150.0), 1.0);
    assert_eq!(
        in1,
        vec![
            Input::HoverStart {
                object: "card".to_owned()
            },
            Input::Click {
                object: "card".to_owned()
            }
        ]
    );

    // Second click 200ms later and 5px away emits Click then DoubleClick.
    let (in2, _) = run_frame(&ctx, &mut view, &player, click_events(155.0, 150.0), 1.2);
    assert_eq!(
        in2,
        vec![
            Input::Click {
                object: "card".to_owned()
            },
            Input::DoubleClick {
                object: "card".to_owned()
            }
        ]
    );

    // Click 600ms later (> 500ms) does not emit DoubleClick.
    let (in3, _) = run_frame(&ctx, &mut view, &player, click_events(155.0, 150.0), 1.8);
    assert_eq!(
        in3,
        vec![Input::Click {
            object: "card".to_owned()
        }]
    );

    // Click 200ms later but 12px away (> 8px) does not emit DoubleClick.
    let (in4, _) = run_frame(&ctx, &mut view, &player, click_events(167.0, 150.0), 2.0);
    assert_eq!(
        in4,
        vec![Input::Click {
            object: "card".to_owned()
        }]
    );
}

#[test]
fn m94_t3_view_background_click_emits_slide_background_click_chrome_does_not() {
    let course: Course = serde_json::from_value(json!({
        "schema_version": coursecraft_course::SCHEMA_VERSION,
        "id": "m94-t3-view-bg",
        "title": "View BG",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "duration_ms": 5000,
                "objects": [{
                    "id": "panel",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#225588" },
                    "frame": { "x": 100, "y": 100, "w": 200, "h": 120 }
                }],
                "triggers": [{
                    "when": { "event": "click_outside", "object": "panel" },
                    "action": { "action": "complete_course", "status": "completed" }
                }]
            }]
        }]
    }))
    .unwrap();
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);

    let ctx = egui::Context::default();
    let mut view = SlideView::new();

    // Empty slide background emits SlideBackgroundClick.
    let (in_bg, _) = run_frame(&ctx, &mut view, &player, click_events(800.0, 500.0), 1.0);
    assert_eq!(in_bg, vec![Input::SlideBackgroundClick]);

    // Covered area (simulating player chrome) does NOT emit SlideBackgroundClick.
    let chrome_rect = egui::Rect::from_min_size(egui::pos2(0.0, 660.0), egui::vec2(1280.0, 60.0));
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(1280.0, 720.0),
        )),
        time: Some(1.2),
        events: click_events(800.0, 690.0),
        ..Default::default()
    };
    let mut chrome_inputs = Vec::new();
    let out = ctx.run_ui(raw, |ui| {
        chrome_inputs = view.show_covered(ui, &player, None, &[chrome_rect]);
    });
    out.drop_without_applying_deltas();
    assert!(
        chrome_inputs.is_empty(),
        "covered chrome click must not emit SlideBackgroundClick: {chrome_inputs:?}"
    );
}

#[test]
fn m94_t3_view_dialog_scrim_click_closes_dialog_without_hitting_base() {
    let course: Course = serde_json::from_value(json!({
        "schema_version": coursecraft_course::SCHEMA_VERSION,
        "id": "m94-t3-view-scrim",
        "title": "View Scrim",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [
            { "name": "base_clicked", "value": 0 },
            { "name": "dlg_outside", "value": 0 }
        ],
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "duration_ms": 5000,
                "objects": [{
                    "id": "base_btn",
                    "kind": { "type": "button", "label": "Base" },
                    "frame": { "x": 50, "y": 50, "w": 160, "h": 60 }
                }],
                "triggers": [
                    {
                        "when": { "event": "timeline_starts", "layer": null },
                        "action": { "action": "show_layer", "layer": "dlg" }
                    },
                    {
                        "when": { "event": "click", "object": "base_btn" },
                        "action": { "action": "set_variable", "variable": "base_clicked", "op": "add", "value": 1 }
                    }
                ],
                "layers": [{
                    "id": "dlg",
                    "name": "Dialog",
                    "presentation": "dialog",
                    "objects": [{
                        "id": "dlg_box",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#FFFFFF" },
                        "frame": { "x": 400, "y": 200, "w": 400, "h": 240 }
                    }],
                    "triggers": [
                        {
                            "when": { "event": "click_outside", "object": "dlg_box" },
                            "action": { "action": "set_variable", "variable": "dlg_outside", "op": "add", "value": 1 }
                        },
                        {
                            "when": { "event": "click_outside", "object": "dlg_box" },
                            "action": { "action": "hide_layer", "layer": "dlg" }
                        }
                    ]
                }]
            }]
        }]
    }))
    .unwrap();
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);
    assert_eq!(player.active_dialog_layer_id(), Some("dlg"));

    let ctx = egui::Context::default();
    let mut view = SlideView::new();

    // Click right over base_btn (which is under the dialog scrim).
    let (inputs, _) = run_frame(&ctx, &mut view, &player, click_events(100.0, 80.0), 1.0);
    assert_eq!(inputs, vec![Input::SlideBackgroundClick]);

    for input in &inputs {
        player.handle(input);
    }
    assert_eq!(
        player.state().variables.get("dlg_outside"),
        Some(&Value::Number(1.0))
    );
    assert_eq!(
        player.state().variables.get("base_clicked"),
        Some(&Value::Number(0.0))
    );
    assert_eq!(player.active_dialog_layer_id(), None);
}

#[test]
fn m94_t3_view_double_click_object_shows_pointing_hand_cursor() {
    let course: Course = serde_json::from_value(json!({
        "schema_version": coursecraft_course::SCHEMA_VERSION,
        "id": "m94-t3-view-cursor",
        "title": "View Cursor",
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
                        "id": "dc_shape",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#225588" },
                        "frame": { "x": 100, "y": 100, "w": 150, "h": 100 }
                    },
                    {
                        "id": "co_shape",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                        "frame": { "x": 350, "y": 100, "w": 150, "h": 100 }
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "double_click", "object": "dc_shape" },
                        "action": { "action": "complete_course", "status": "completed" }
                    },
                    {
                        "when": { "event": "click_outside", "object": "co_shape" },
                        "action": { "action": "complete_course", "status": "completed" }
                    }
                ]
            }]
        }]
    }))
    .unwrap();
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);

    let ctx = egui::Context::default();
    let mut view = SlideView::new();

    let (_, dc_cursor) = run_frame(
        &ctx,
        &mut view,
        &player,
        vec![Event::PointerMoved(egui::pos2(150.0, 150.0))],
        0.1,
    );
    assert_eq!(dc_cursor, CursorIcon::PointingHand);

    let (_, co_cursor) = run_frame(
        &ctx,
        &mut view,
        &player,
        vec![Event::PointerMoved(egui::pos2(400.0, 150.0))],
        0.2,
    );
    assert_eq!(co_cursor, CursorIcon::Default);
}

#[test]
fn m94_t3_view_lightbox_transition_resets_double_click_tracker() {
    let course: Course = serde_json::from_value(json!({
        "schema_version": coursecraft_course::SCHEMA_VERSION,
        "id": "m94-t3-view-lb-dc",
        "title": "View Lightbox DC",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [
                {
                    "id": "s1",
                    "title": "Base",
                    "duration_ms": 5000,
                    "objects": [{
                        "id": "card",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#225588" },
                        "frame": { "x": 400, "y": 200, "w": 480, "h": 320 }
                    }],
                    "triggers": [
                        {
                            "when": { "event": "click", "object": "card" },
                            "action": { "action": "lightbox_slide", "slide": "lb" }
                        },
                        {
                            "when": { "event": "double_click", "object": "card" },
                            "action": { "action": "complete_course", "status": "completed" }
                        }
                    ]
                },
                {
                    "id": "lb",
                    "title": "Lightbox",
                    "duration_ms": 5000,
                    "objects": [{
                        "id": "card",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                        "frame": { "x": 400, "y": 200, "w": 480, "h": 320 }
                    }],
                    "triggers": [{
                        "when": { "event": "double_click", "object": "card" },
                        "action": { "action": "complete_course", "status": "completed" }
                    }]
                }
            ]
        }]
    }))
    .unwrap();
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);

    let ctx = egui::Context::default();
    let mut view = SlideView::new();

    // Click `card` at slide center (640, 360) on `s1` at t=1.0s, which opens lightbox `lb`.
    let (in1, _) = run_frame(&ctx, &mut view, &player, click_events(640.0, 360.0), 1.0);
    assert!(in1.contains(&Input::Click {
        object: "card".to_owned()
    }));
    for input in &in1 {
        player.handle(input);
    }
    assert!(player.lightbox_open());

    // Click `card` at the same slide coordinates inside `lb` 200ms later:
    // opening the lightbox must reset the double-click tracker, so only Click fires.
    let (in2, _) = run_frame(&ctx, &mut view, &player, click_events(640.0, 360.0), 1.2);
    assert!(in2.contains(&Input::Click {
        object: "card".to_owned()
    }));
    assert!(
        !in2.iter().any(|i| matches!(i, Input::DoubleClick { .. })),
        "opening a lightbox must reset double-click tracking: {in2:?}"
    );

    // Close the lightbox and click `card` on `s1` 200ms later:
    // closing the lightbox must also reset the double-click tracker.
    player.handle(&Input::CloseLightbox);
    assert!(!player.lightbox_open());
    let (in3, _) = run_frame(&ctx, &mut view, &player, click_events(640.0, 360.0), 1.4);
    assert!(in3.contains(&Input::Click {
        object: "card".to_owned()
    }));
    assert!(
        !in3.iter().any(|i| matches!(i, Input::DoubleClick { .. })),
        "closing a lightbox must reset double-click tracking: {in3:?}"
    );
}
