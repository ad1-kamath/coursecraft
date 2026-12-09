//! M87 S2: scale in object states (render, hit-testing and the hover hold).

use coursecraft_course::Course;
use coursecraft_logic::{Input, ObjectSample, Player};
use egui::{Event, Pos2, RawInput, Rect, vec2};

use crate::compose::{Hit, apply_sample_to_items, compose_object_items, compose_with_pointer};
use crate::view::SlideView;

fn course_with(objects: serde_json::Value) -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "c-m87",
        "title": "M87",
        "slide_size": { "w": 1280, "h": 720 },
        "theme": { "accent": "#2E6F9E", "text": "#111111", "background": "#FFFFFF", "font": "Inter" },
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "One", "objects": objects
        }] }]
    }))
    .expect("valid course")
}

fn button(extra_states: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "id": "btn",
        "name": "Button",
        "frame": { "x": 100, "y": 200, "w": 160, "h": 48 },
        "kind": { "type": "button", "label": "Go", "fill": "#2E6F9E" },
        "states": extra_states
    })
}

fn background() -> serde_json::Value {
    serde_json::json!({
        "id": "bg",
        "name": "Background",
        "frame": { "x": 0, "y": 0, "w": 1280, "h": 720 },
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#EEEEEE" }
    })
}

fn frame(
    ctx: &egui::Context,
    view: &mut SlideView,
    player: &Player<'_>,
    pos: (f32, f32),
    time: f64,
) -> Vec<Input> {
    let mut inputs = Vec::new();
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))),
        events: vec![Event::PointerMoved(egui::pos2(pos.0, pos.1))],
        time: Some(time),
        ..Default::default()
    };
    let mut out = ctx.run_ui(raw, |ui| {
        inputs = view.show(ui, player, None);
    });
    out.textures_delta.clear();
    inputs
}

#[test]
fn scale_state_grows_object_and_extras_about_the_centre() {
    let course = course_with(serde_json::json!([button(serde_json::json!([{
        "name": "big",
        "scale": 2.0,
        "extras": [{
            "id": "badge",
            "frame": { "x": 0, "y": 0, "w": 20, "h": 20 },
            "kind": { "type": "shape", "shape": "ellipse", "fill": "#22C55E" }
        }]
    }]))]));
    let object = &course.scenes[0].slides[0].objects[0];
    let items = compose_object_items(object, "big", None, None);
    assert_eq!(items.len(), 2);
    let parent = items[0].rect;
    assert!((parent.center().x - 180.0).abs() < 0.01);
    assert!((parent.center().y - 224.0).abs() < 0.01);
    assert!((parent.width() - 320.0).abs() < 0.01);
    assert!((parent.height() - 96.0).abs() < 0.01);
    assert_eq!(items[0].anim.scale, (2.0, 2.0));
    assert!((items[0].anim.state_scale - 2.0).abs() < f32::EPSILON);
    // The badge sat at the parent's top-left corner (100, 200) with size 20x20; it moves out
    // with the corner and doubles.
    let badge = items[1].rect;
    assert!((badge.width() - 40.0).abs() < 0.01);
    assert!((badge.center().x - (180.0 + (110.0 - 180.0) * 2.0)).abs() < 0.01);
    // Without the state nothing changes.
    let normal = compose_object_items(object, "normal", None, None);
    assert_eq!(normal[0].rect.width(), 160.0);
    assert!(normal[0].anim.is_identity());
}

#[test]
fn state_scale_composes_with_an_animation_sample() {
    let course = course_with(serde_json::json!([button(serde_json::json!([
        { "name": "big", "scale": 2.0 }
    ]))]));
    let object = &course.scenes[0].slides[0].objects[0];
    let mut items = compose_object_items(object, "big", None, None);
    apply_sample_to_items(
        &mut items,
        &ObjectSample {
            scale: (0.5, 0.5),
            ..ObjectSample::IDENTITY
        },
    );
    // 2 x 0.5: the box is back to its base size, and the painter still lays the
    // content out at the state's size (rect / anim.scale = 2 x base).
    assert!((items[0].rect.width() - 160.0).abs() < 0.01);
    assert_eq!(items[0].anim.scale, (1.0, 1.0));
    assert!((items[0].anim.state_scale - 2.0).abs() < f32::EPSILON);
}

#[test]
fn hostile_state_scale_is_clamped_when_read() {
    let course = course_with(serde_json::json!([button(serde_json::json!([
        { "name": "huge", "scale": 1000000.0 },
        { "name": "tiny", "scale": -4.0 }
    ]))]));
    let states = &course.scenes[0].slides[0].objects[0].states;
    assert_eq!(states[0].scale, Some(5.0));
    assert_eq!(states[1].scale, Some(0.1));
}

#[test]
fn hover_state_scale_changes_the_hit_box() {
    let course = course_with(serde_json::json!([button(serde_json::json!([
        { "name": "hover", "scale": 0.5 }
    ]))]));
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    let items = compose_with_pointer(&player, Some("btn"), None);
    let item = items
        .iter()
        .find(|i| i.hit == Hit::Object("btn".into()))
        .expect("button");
    assert!((item.rect.width() - 80.0).abs() < 0.01);
    assert!(crate::compose::item_hit_test(
        item,
        egui::pos2(180.0, 224.0)
    ));
    assert!(!crate::compose::item_hit_test(
        item,
        egui::pos2(105.0, 205.0)
    ));
}

#[test]
fn shrinking_hover_keeps_hold_over_a_background_shape() {
    let course = course_with(serde_json::json!([
        background(),
        button(serde_json::json!([{ "name": "hover", "scale": 0.5 }]))
    ]));
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::new();
    frame(&ctx, &mut view, &player, (700.0, 500.0), 0.0);
    // Enter the button at its centre: hover starts and it shrinks.
    let inputs = frame(&ctx, &mut view, &player, (180.0, 224.0), 0.1);
    assert!(
        inputs
            .iter()
            .any(|i| matches!(i, Input::HoverStart { object } if object == "btn")),
        "{inputs:?}"
    );
    // Draw the shrunken frame, then move into the ring the shrink uncovered. The topmost hit
    // is now the background below the button, which must not take the hover.
    frame(&ctx, &mut view, &player, (180.0, 224.0), 0.2);
    let inputs = frame(&ctx, &mut view, &player, (105.0, 205.0), 0.3);
    assert!(
        !inputs
            .iter()
            .any(|i| matches!(i, Input::HoverEnd { .. } | Input::HoverStart { .. })),
        "no flicker in the ring: {inputs:?}"
    );
    assert_eq!(view.hovered_object(), Some("btn"));
    // Leaving the base box ends the hover.
    let inputs = frame(&ctx, &mut view, &player, (60.0, 160.0), 0.4);
    assert!(
        inputs
            .iter()
            .any(|i| matches!(i, Input::HoverEnd { object } if object == "btn")),
        "{inputs:?}"
    );
}

#[test]
fn an_object_drawn_above_takes_the_hover_from_the_ring() {
    let course = course_with(serde_json::json!([
        button(serde_json::json!([{ "name": "hover", "scale": 0.5 }])),
        {
            "id": "cover",
            "name": "Cover",
            "frame": { "x": 100, "y": 200, "w": 30, "h": 48 },
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" }
        }
    ]));
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::new();
    frame(&ctx, &mut view, &player, (700.0, 500.0), 0.0);
    frame(&ctx, &mut view, &player, (180.0, 224.0), 0.1);
    frame(&ctx, &mut view, &player, (180.0, 224.0), 0.2);
    let inputs = frame(&ctx, &mut view, &player, (105.0, 205.0), 0.3);
    assert!(
        inputs
            .iter()
            .any(|i| matches!(i, Input::HoverEnd { object } if object == "btn")),
        "{inputs:?}"
    );
}
