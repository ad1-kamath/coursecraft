//! M100 s14a: the desktop and web player keep off-slide objects clipped and unclickable.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{Course, Value};
use egui::{Event, Modifiers, PointerButton, pos2};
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
fn m100_s14a_learners_never_see_off_slide_in_player() {
    let raw = json!({
        "schema_version": coursecraft_course::SCHEMA_VERSION,
        "id": "s14a-player",
        "title": "S14a player",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [{ "name": "clicked", "value": "" }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "background": "#FFFFFF",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "off",
                        "kind": { "type": "button", "label": "Off", "fill": "#FF0000" },
                        "frame": { "x": -200, "y": 100, "w": 120, "h": 80 }
                    },
                    {
                        "id": "on",
                        "kind": { "type": "button", "label": "On", "fill": "#0000FF" },
                        "frame": { "x": 100, "y": 100, "w": 160, "h": 80 }
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "click", "object": "off" },
                        "action": { "action": "set_variable", "variable": "clicked", "value": "off" }
                    },
                    {
                        "when": { "event": "click", "object": "on" },
                        "action": { "action": "set_variable", "variable": "clicked", "value": "on" }
                    }
                ]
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
    // Wider than the slide: the grey stage around the slide is present but must
    // not reveal or hit the off-slide object.
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 720.0));
    let mut time = 0.0;
    let run_frame = |playing: &mut Playing, time: &mut f64, events: Vec<Event>| {
        *time += 0.1;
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

    run_frame(&mut playing, &mut time, Vec::new());
    let t = playing.view.last_transform().expect("slide transform");
    let off_screen = t.to_screen_pos(pos2(-140.0, 140.0));
    assert!(
        screen.contains(off_screen) && !t.slide_rect().contains(off_screen),
        "off-slide object lies in the visible stage around the slide: {off_screen:?}, slide {:?}",
        t.slide_rect()
    );
    run_frame(&mut playing, &mut time, click_events(off_screen));
    assert_eq!(
        playing.player.variable("clicked"),
        Some(&Value::Text(String::new())),
        "clicking where an off-slide object sits must not reach it"
    );

    let on_screen = t.to_screen_pos(pos2(180.0, 140.0));
    run_frame(&mut playing, &mut time, click_events(on_screen));
    assert_eq!(
        playing.player.variable("clicked"),
        Some(&Value::Text("on".to_owned())),
        "the on-slide object still responds to clicks"
    );
}
