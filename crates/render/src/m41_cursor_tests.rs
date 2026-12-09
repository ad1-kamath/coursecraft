//! M41 task 6: the slide view applies the resolved slide cursor.

use coursecraft_course::Course;
use coursecraft_logic::{Input, Player};
use egui::{CursorIcon, Event, Pos2, RawInput, Rect, vec2};

use crate::cursor::ResolvedCursor;
use crate::view::SlideView;

fn run_frame(
    ctx: &egui::Context,
    view: &mut SlideView,
    player: &Player<'_>,
    x: f32,
    y: f32,
    time: f64,
) -> CursorIcon {
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))),
        events: vec![Event::PointerMoved(egui::pos2(x, y))],
        time: Some(time),
        ..Default::default()
    };
    let mut out = ctx.run_ui(raw, |ui| {
        let _ = view.show(ui, player, None);
    });
    out.textures_delta.clear();
    out.platform_output.cursor_icon
}

fn course_with_cursor(cursor: serde_json::Value) -> Course {
    let raw = serde_json::json!({
        "schema_version": 1,
        "id": "c-m41-cursor",
        "title": "M41 cursor",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene-1", "title": "Scene 1",
            "slides": [{
                "id": "s1", "title": "Slide 1",
                "cursor": cursor,
                "objects": [
                    { "id": "plain", "name": "Plain",
                      "frame": { "x": 100, "y": 100, "w": 200, "h": 100 },
                      "kind": { "type": "shape", "shape": "rectangle", "fill": "#CCCCCC" } },
                    { "id": "btn", "name": "Go",
                      "frame": { "x": 400, "y": 100, "w": 200, "h": 60 },
                      "kind": { "type": "button", "label": "Go" } }
                ]
            }]
        }]
    });
    serde_json::from_value(raw).expect("valid course")
}

#[test]
fn builtin_slide_cursor_shows_over_plain_and_hand_over_button() {
    let course = course_with_cursor(serde_json::json!({ "type": "builtin", "kind": "crosshair" }));
    let mut player = Player::new(&course).expect("player");
    let _ = player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::default();

    assert_eq!(
        run_frame(&ctx, &mut view, &player, 200.0, 150.0, 0.1),
        CursorIcon::Crosshair
    );
    assert_eq!(
        view.last_resolved_cursor(),
        Some(&ResolvedCursor::Builtin(
            coursecraft_course::BuiltinCursor::Crosshair
        ))
    );
    assert_eq!(
        run_frame(&ctx, &mut view, &player, 500.0, 130.0, 0.2),
        CursorIcon::PointingHand,
        "a clickable object keeps the hand"
    );
}

#[test]
fn hidden_slide_cursor_hides_even_over_a_button() {
    let course = course_with_cursor(serde_json::json!({ "type": "builtin", "kind": "none" }));
    let mut player = Player::new(&course).expect("player");
    let _ = player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::default();

    assert_eq!(
        run_frame(&ctx, &mut view, &player, 500.0, 130.0, 0.1),
        CursorIcon::None
    );
    assert_eq!(
        run_frame(&ctx, &mut view, &player, 200.0, 150.0, 0.2),
        CursorIcon::None
    );
}

#[test]
fn picture_cursor_resolves_and_falls_back_without_media() {
    let course = course_with_cursor(serde_json::json!({
        "type": "picture", "src": "cursor.png", "hotspot_x": 3, "hotspot_y": 1
    }));
    let mut player = Player::new(&course).expect("player");
    let _ = player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::default();

    // No media source in this harness: the picture cannot load yet, so the
    // visible arrow stays (and the resolution still reports the picture).
    assert_eq!(
        run_frame(&ctx, &mut view, &player, 200.0, 150.0, 0.1),
        CursorIcon::Default
    );
    assert_eq!(
        view.last_resolved_cursor(),
        Some(&ResolvedCursor::Picture {
            src: "cursor.png".into(),
            hotspot_x: 3,
            hotspot_y: 1,
        })
    );
    // Over the button the hand wins over the picture too.
    assert_eq!(
        run_frame(&ctx, &mut view, &player, 500.0, 130.0, 0.2),
        CursorIcon::PointingHand
    );
}
