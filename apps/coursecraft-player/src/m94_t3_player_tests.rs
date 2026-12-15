//! M94 T3: End-to-end player shell tests for DoubleClick and ClickOutside.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{Course, Value};
use egui::{Event, Modifiers, PointerButton};
use serde_json::json;

use crate::app::Playing;

fn click_events(pos: egui::Pos2) -> Vec<Event> {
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
fn m94_t3_player_double_click_and_click_outside_with_chrome_and_dialog_scrim() {
    let raw = json!({
        "schema_version": coursecraft_course::SCHEMA_VERSION,
        "id": "m94-t3-player",
        "title": "M94 T3 Player",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [
            { "name": "dc_count", "value": 0 },
            { "name": "base_outside", "value": 0 },
            { "name": "dlg_outside", "value": 0 }
        ],
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "card",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#225588" },
                        "frame": { "x": 100, "y": 100, "w": 200, "h": 120 }
                    },
                    {
                        "id": "open_dlg",
                        "kind": { "type": "button", "label": "Open" },
                        "frame": { "x": 400, "y": 100, "w": 140, "h": 50 }
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "double_click", "object": "card" },
                        "action": { "action": "set_variable", "variable": "dc_count", "op": "add", "value": 1 }
                    },
                    {
                        "when": { "event": "click_outside", "object": "card" },
                        "action": { "action": "set_variable", "variable": "base_outside", "op": "add", "value": 1 }
                    },
                    {
                        "when": { "event": "click", "object": "open_dlg" },
                        "action": { "action": "show_layer", "layer": "dlg" }
                    }
                ],
                "layers": [{
                    "id": "dlg",
                    "name": "Dialog",
                    "presentation": "dialog",
                    "objects": [{
                        "id": "dlg_panel",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#FFFFFF" },
                        "frame": { "x": 400, "y": 240, "w": 400, "h": 240 }
                    }],
                    "triggers": [
                        {
                            "when": { "event": "click_outside", "object": "dlg_panel" },
                            "action": { "action": "set_variable", "variable": "dlg_outside", "op": "add", "value": 1 }
                        },
                        {
                            "when": { "event": "click_outside", "object": "dlg_panel" },
                            "action": { "action": "hide_layer", "layer": "dlg" }
                        }
                    ]
                }]
            }]
        }]
    });
    let course = Course::from_json(&raw.to_string()).expect("valid course");
    let mut playing = Playing::from_course(course, false)
        .expect("valid playing")
        .with_backend(Box::new(coursecraft_playback::NullBackend::new()));
    playing.frame.reduced_motion = true;
    playing.frame.awaiting_start = false;
    playing.handle_input(&coursecraft_logic::Input::Start, None);

    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 720.0));
    let mut time = 0.0;

    let run_frame = |playing: &mut Playing, time: &mut f64, dt: f64, events: Vec<Event>| {
        *time += dt;
        let raw = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(*time),
            events,
            ..Default::default()
        };
        let out = ctx.run_ui(raw, |ui| {
            playing.show_ui(ui);
        });
        out.drop_without_applying_deltas();
    };

    // Initial layout frame to establish last_transform.
    run_frame(&mut playing, &mut time, 0.02, Vec::new());
    let t = playing.view.last_transform().expect("slide transform");
    let card_screen = t.to_screen_pos(egui::pos2(200.0, 160.0));
    let bg_screen = t.to_screen_pos(egui::pos2(900.0, 500.0));
    let open_dlg_screen = t.to_screen_pos(egui::pos2(470.0, 125.0));

    // Double-click card within 500ms.
    run_frame(&mut playing, &mut time, 0.1, click_events(card_screen));
    run_frame(&mut playing, &mut time, 0.2, click_events(card_screen));
    assert_eq!(
        playing.player.state().variables.get("dc_count"),
        Some(&Value::Number(1.0))
    );

    // Click empty slide background -> fires card's ClickOutside.
    run_frame(&mut playing, &mut time, 0.1, click_events(bg_screen));
    assert_eq!(
        playing.player.state().variables.get("base_outside"),
        Some(&Value::Number(1.0))
    );

    // Click player chrome (bottom strip area) -> does NOT fire ClickOutside.
    let chrome_pos = egui::pos2(640.0, 705.0);
    run_frame(&mut playing, &mut time, 0.1, click_events(chrome_pos));
    assert_eq!(
        playing.player.state().variables.get("base_outside"),
        Some(&Value::Number(1.0))
    );

    // Open dialog layer.
    run_frame(&mut playing, &mut time, 0.1, click_events(open_dlg_screen));
    assert_eq!(playing.player.active_dialog_layer_id(), Some("dlg"));

    // Click scrim (over card, outside dlg_panel) -> closes dialog, fires dlg_outside,
    // does NOT fire base_outside or dc_count.
    run_frame(&mut playing, &mut time, 0.1, click_events(card_screen));
    assert_eq!(playing.player.active_dialog_layer_id(), None);
    assert_eq!(
        playing.player.state().variables.get("dlg_outside"),
        Some(&Value::Number(1.0))
    );
    assert_eq!(
        playing.player.state().variables.get("base_outside"),
        Some(&Value::Number(1.0))
    );
    assert_eq!(
        playing.player.state().variables.get("dc_count"),
        Some(&Value::Number(1.0))
    );
}
