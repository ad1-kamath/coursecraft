//! M98 s1: Regression tests for M8, M9, M10, L2, L3 in `coursecraft-render`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{Course, Value};
use coursecraft_logic::{Input, Player};
use egui::{Event, Modifiers, PointerButton};
use serde_json::json;

use crate::SlideView;
use crate::focus::{ExternalFocus, FocusManager, FocusTarget};

fn run_frame(
    ctx: &egui::Context,
    view: &mut SlideView,
    player: &Player<'_>,
    events: Vec<Event>,
    time_s: f64,
) -> Vec<Input> {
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
    out.drop_without_applying_deltas();
    inputs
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

fn focus_update(ctx: &egui::Context, focus: &mut FocusManager, player: &Player<'_>) -> Vec<Input> {
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(1280.0, 720.0),
        )),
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
fn m98_m8_keyboard_focus_hover_restore_runs_when_zoom_or_dialog_opens() {
    // 1. Zoom opens while keyboard focus is on hovered zoomable picture
    let c_zoom: Course = serde_json::from_value(json!({
        "schema_version": coursecraft_course::SCHEMA_VERSION,
        "id": "m98-m8-zoom",
        "title": "M8 zoom",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [
                    {
                        "id": "pic",
                        "kind": { "type": "image", "src": "a.png", "zoomable": true },
                        "description": "Zoomable picture",
                        "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 90.0 }
                    },
                    {
                        "id": "tip",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#CCCCCC" },
                        "frame": { "x": 300.0, "y": 100.0, "w": 120.0, "h": 40.0 },
                        "states": [{ "name": "shown", "fill": "#336699" }]
                    }
                ],
                "triggers": [{
                    "when": { "event": "hover_start", "object": "pic", "restore_on_end": true },
                    "action": { "action": "change_state", "object": "tip", "state": "shown" }
                }]
            }]
        }]
    }))
    .unwrap();
    let mut p = Player::new(&c_zoom).unwrap();
    p.handle(&Input::Start);

    let ctx = egui::Context::default();
    let mut focus = FocusManager::default();
    focus.external(ExternalFocus::Focused(FocusTarget::Object("pic".into())));
    for inp in focus_update(&ctx, &mut focus, &p) {
        p.handle(&inp);
    }
    assert_eq!(p.object_state("tip"), Some("shown"));

    p.handle(&Input::Click {
        object: "pic".into(),
    });
    assert_eq!(p.zoomed_object(), Some("pic"));

    let inputs = focus_update(&ctx, &mut focus, &p);
    assert!(
        inputs
            .iter()
            .any(|i| matches!(i, Input::HoverEnd { object } if object == "pic")),
        "expected HoverEnd for pic when zoom opened: {inputs:?}"
    );
    for inp in inputs {
        p.handle(&inp);
    }
    assert_eq!(p.object_state("tip"), Some("normal"));

    // 2. Dialog opens while keyboard focus is on hovered button
    let c_dlg: Course = serde_json::from_value(json!({
        "schema_version": coursecraft_course::SCHEMA_VERSION,
        "id": "m98-m8-dlg",
        "title": "M8 dialog",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [
                    {
                        "id": "btn",
                        "kind": { "type": "button", "label": "Open" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 40.0 }
                    },
                    {
                        "id": "tip",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#CCCCCC" },
                        "frame": { "x": 300.0, "y": 100.0, "w": 120.0, "h": 40.0 },
                        "states": [{ "name": "shown", "fill": "#336699" }]
                    }
                ],
                "layers": [{
                    "id": "dlg",
                    "name": "Dialog",
                    "presentation": "dialog",
                    "objects": [{
                        "id": "ok",
                        "kind": { "type": "button", "label": "OK" },
                        "frame": { "x": 200.0, "y": 200.0, "w": 100.0, "h": 40.0 }
                    }]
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
    }))
    .unwrap();
    let mut p_dlg = Player::new(&c_dlg).unwrap();
    p_dlg.handle(&Input::Start);
    let ctx_dlg = egui::Context::default();
    let mut focus_dlg = FocusManager::default();
    focus_dlg.external(ExternalFocus::Focused(FocusTarget::Object("btn".into())));
    for inp in focus_update(&ctx_dlg, &mut focus_dlg, &p_dlg) {
        p_dlg.handle(&inp);
    }
    assert_eq!(p_dlg.object_state("tip"), Some("shown"));

    p_dlg.handle(&Input::Click {
        object: "btn".into(),
    });
    let inputs_dlg = focus_update(&ctx_dlg, &mut focus_dlg, &p_dlg);
    assert!(
        inputs_dlg
            .iter()
            .any(|i| matches!(i, Input::HoverEnd { object } if object == "btn")),
        "expected HoverEnd for btn when dialog opened: {inputs_dlg:?}"
    );
    for inp in inputs_dlg {
        p_dlg.handle(&inp);
    }
    assert_eq!(p_dlg.object_state("tip"), Some("normal"));
}

#[test]
fn m98_m9_double_click_does_not_leak_across_slide_jump_from_click_trigger() {
    let course: Course = serde_json::from_value(json!({
        "schema_version": coursecraft_course::SCHEMA_VERSION,
        "id": "m98-m9",
        "title": "M9",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [
            { "name": "clicks", "value": 0 },
            { "name": "s2_dc", "value": 0 }
        ],
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "objects": [{
                        "id": "card",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#225588" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 120.0 }
                    }],
                    "triggers": [
                        {
                            "when": { "event": "click", "object": "card" },
                            "action": { "action": "set_variable", "variable": "clicks", "op": "add", "value": 1 }
                        },
                        {
                            "when": { "event": "click", "object": "card" },
                            "condition": { "compare": { "variable": "clicks", "op": "eq", "value": 2 } },
                            "action": { "action": "jump_to_slide", "target": { "id": "s2" } }
                        },
                        {
                            "when": { "event": "double_click", "object": "card" },
                            "action": { "action": "set_variable", "variable": "clicks", "op": "add", "value": 10 }
                        }
                    ]
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "objects": [{
                        "id": "card",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 120.0 }
                    }],
                    "triggers": [{
                        "when": { "event": "double_click", "object": "card" },
                        "action": { "action": "set_variable", "variable": "s2_dc", "op": "add", "value": 1 }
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
    let _ = run_frame(&ctx, &mut view, &player, Vec::new(), 0.0);

    let first = run_frame(&ctx, &mut view, &player, click_events(200.0, 160.0), 1.0);
    for inp in first {
        player.handle(&inp);
    }
    assert_eq!(player.current_slide().unwrap().id, "s1");

    let second = run_frame(&ctx, &mut view, &player, click_events(200.0, 160.0), 1.2);
    assert!(
        second
            .iter()
            .any(|i| matches!(i, Input::DoubleClick { object } if object == "card")),
        "expected SlideView to emit DoubleClick: {second:?}"
    );
    for inp in second {
        player.handle(&inp);
    }
    assert_eq!(player.current_slide().unwrap().id, "s2");
    assert_eq!(player.variable("s2_dc"), Some(&Value::Number(0.0)));
}

#[test]
fn m98_m10_pointer_click_on_checkbox_fires_click_outside() {
    let course: Course = serde_json::from_value(json!({
        "schema_version": coursecraft_course::SCHEMA_VERSION,
        "id": "m98-m10-render",
        "title": "M10 render",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [
            { "name": "checked", "value": false },
            { "name": "outside", "value": 0 }
        ],
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [
                    {
                        "id": "panel",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#225588" },
                        "frame": { "x": 50.0, "y": 50.0, "w": 120.0, "h": 80.0 }
                    },
                    {
                        "id": "check",
                        "kind": { "type": "checkbox", "variable": "checked", "label": "Agree" },
                        "frame": { "x": 300.0, "y": 100.0, "w": 160.0, "h": 40.0 }
                    }
                ],
                "triggers": [{
                    "when": { "event": "click_outside", "object": "panel" },
                    "action": { "action": "set_variable", "variable": "outside", "op": "add", "value": 1 }
                }]
            }]
        }]
    }))
    .unwrap();
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);

    let ctx = egui::Context::default();
    let mut view = SlideView::new();
    let _ = run_frame(&ctx, &mut view, &player, Vec::new(), 0.0);

    let inputs = run_frame(&ctx, &mut view, &player, click_events(320.0, 120.0), 1.0);
    assert!(
        inputs
            .iter()
            .any(|i| matches!(i, Input::SetInputValue { object, .. } if object == "check")),
        "expected SetInputValue on check: {inputs:?}"
    );
    for inp in inputs {
        player.handle(&inp);
    }
    assert_eq!(player.variable("outside"), Some(&Value::Number(1.0)));
}

#[test]
fn m98_l2_double_click_pair_reset_by_marker_and_input_click() {
    let course: Course = serde_json::from_value(json!({
        "schema_version": coursecraft_course::SCHEMA_VERSION,
        "id": "m98-l2",
        "title": "L2",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [{ "name": "checked", "value": false }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [
                    {
                        "id": "card",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#225588" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 140.0, "h": 100.0 }
                    },
                    {
                        "id": "mk",
                        "kind": { "type": "marker", "title": "Info", "body": "Body" },
                        "frame": { "x": 300.0, "y": 100.0, "w": 40.0, "h": 40.0 }
                    },
                    {
                        "id": "check",
                        "kind": { "type": "checkbox", "variable": "checked", "label": "Agree" },
                        "frame": { "x": 450.0, "y": 100.0, "w": 160.0, "h": 40.0 }
                    }
                ],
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
    let _ = run_frame(&ctx, &mut view, &player, Vec::new(), 0.0);

    // Click card at 1.0s, click marker at 1.1s, click card at 1.25s -> no DoubleClick
    let _ = run_frame(&ctx, &mut view, &player, click_events(150.0, 150.0), 1.0);
    let _ = run_frame(&ctx, &mut view, &player, click_events(320.0, 120.0), 1.1);
    let after_marker = run_frame(&ctx, &mut view, &player, click_events(150.0, 150.0), 1.25);
    assert!(
        !after_marker
            .iter()
            .any(|i| matches!(i, Input::DoubleClick { .. })),
        "marker click must reset double-click pair: {after_marker:?}"
    );

    // Click card at 2.0s, click checkbox at 2.1s, click card at 2.25s -> no DoubleClick
    let _ = run_frame(&ctx, &mut view, &player, click_events(150.0, 150.0), 2.0);
    let _ = run_frame(&ctx, &mut view, &player, click_events(480.0, 120.0), 2.1);
    let after_input = run_frame(&ctx, &mut view, &player, click_events(150.0, 150.0), 2.25);
    assert!(
        !after_input
            .iter()
            .any(|i| matches!(i, Input::DoubleClick { .. })),
        "checkbox click must reset double-click pair: {after_input:?}"
    );
}

#[test]
fn m98_l3_double_click_window_rejects_500_99ms_gap() {
    let course: Course = serde_json::from_value(json!({
        "schema_version": coursecraft_course::SCHEMA_VERSION,
        "id": "m98-l3",
        "title": "L3",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [{
                    "id": "card",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#225588" },
                    "frame": { "x": 100.0, "y": 100.0, "w": 140.0, "h": 100.0 }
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
    let _ = run_frame(&ctx, &mut view, &player, Vec::new(), 0.0);

    // 1.0000001 and 1.5009999 -> gap 500.9998 ms -> must NOT emit DoubleClick
    let _ = run_frame(
        &ctx,
        &mut view,
        &player,
        click_events(150.0, 150.0),
        1.000_000_1,
    );
    let too_slow = run_frame(
        &ctx,
        &mut view,
        &player,
        click_events(150.0, 150.0),
        1.500_999_9,
    );
    assert!(
        !too_slow
            .iter()
            .any(|i| matches!(i, Input::DoubleClick { .. })),
        "500.9998 ms gap must not emit DoubleClick: {too_slow:?}"
    );

    // Fresh pair at 3.0 and 3.5 (exact 500 ms, > 500 ms after 1.500_999_9) -> MUST emit DoubleClick
    let _ = run_frame(&ctx, &mut view, &player, click_events(150.0, 150.0), 3.0);
    let exact = run_frame(&ctx, &mut view, &player, click_events(150.0, 150.0), 3.5);
    assert!(
        exact
            .iter()
            .any(|i| matches!(i, Input::DoubleClick { object } if object == "card")),
        "exact 500 ms gap must emit DoubleClick: {exact:?}"
    );
}
