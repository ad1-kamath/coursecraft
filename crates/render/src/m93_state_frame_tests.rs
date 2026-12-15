//! M93 T4: `StateDef.frame` runtime, render, hit-testing, focus, accessibility and transition tests.

use coursecraft_course::Course;
use coursecraft_logic::{Input, ObjectSample, Player};
use egui::{Event, Pos2, RawInput, Rect, vec2};

use crate::access::build_access_tree;
use crate::compose::{Hit, Visual, apply_sample_to_items, compose_object_items};
use crate::player_frame::PlayerFrame;
use crate::text_layout::layout_text;
use crate::view::SlideView;

fn course_with(objects: serde_json::Value) -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "c-m93-t4",
        "title": "M93 T4",
        "slide_size": { "w": 1280, "h": 720 },
        "theme": { "accent": "#2E6F9E", "text": "#111111", "background": "#FFFFFF", "font": "Inter" },
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "One", "objects": objects
        }] }]
    }))
    .expect("valid course")
}

fn step_view(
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
fn m93_t4_state_frame_replaces_rect_and_hit_box() {
    let course = course_with(serde_json::json!([{
        "id": "btn",
        "name": "Button",
        "frame": { "x": 100, "y": 200, "w": 160, "h": 48 },
        "initial_state": "moved",
        "kind": { "type": "button", "label": "Go", "fill": "#2E6F9E" },
        "states": [{
            "name": "moved",
            "frame": { "x": 400, "y": 300, "w": 220, "h": 80 }
        }]
    }]));

    let object = &course.scenes[0].slides[0].objects[0];
    let items = compose_object_items(object, "moved", None, None);
    assert_eq!(items.len(), 1);
    assert!((items[0].rect.min.x - 400.0).abs() < 0.01);
    assert!((items[0].rect.min.y - 300.0).abs() < 0.01);
    assert!((items[0].rect.width() - 220.0).abs() < 0.01);
    assert!((items[0].rect.height() - 80.0).abs() < 0.01);

    let mut player = Player::new(&course).expect("valid player");
    player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::new();

    // Pointer inside base frame (150, 220) does not hover the moved button.
    let miss = step_view(&ctx, &mut view, &player, (150.0, 220.0), 0.0);
    assert!(!miss.iter().any(|i| matches!(i, Input::HoverStart { .. })));

    // Pointer inside state frame (450, 340) hovers the moved button.
    let hit = step_view(&ctx, &mut view, &player, (450.0, 340.0), 0.1);
    assert!(
        hit.iter()
            .any(|i| matches!(i, Input::HoverStart { object } if object == "btn"))
    );
}

#[test]
fn m93_t4_state_frame_rewraps_text_to_new_width() {
    let course = course_with(serde_json::json!([{
        "id": "txt",
        "name": "Text",
        "frame": { "x": 40, "y": 40, "w": 400, "h": 200 },
        "kind": {
            "type": "text",
            "text": "One two three four five six seven eight nine ten eleven twelve",
            "style": { "size": 16.0 }
        },
        "states": [{
            "name": "narrow",
            "frame": { "x": 40, "y": 40, "w": 80, "h": 200 }
        }]
    }]));

    let object = &course.scenes[0].slides[0].objects[0];
    let wide_items = compose_object_items(object, "normal", None, None);
    let narrow_items = compose_object_items(object, "narrow", None, None);
    assert!((wide_items[0].rect.width() - 400.0).abs() < 0.01);
    assert!((narrow_items[0].rect.width() - 80.0).abs() < 0.01);

    let ctx = egui::Context::default();
    let mut init_out = ctx.run_ui(RawInput::default(), |_| {});
    init_out.textures_delta.clear();
    let measure = |item: &crate::compose::DrawItem| -> f32 {
        let Visual::Text {
            runs,
            paragraphs,
            align,
            valign,
            autofit,
            ..
        } = &item.visual
        else {
            panic!("expected Visual::Text");
        };
        let laid = layout_text(
            &ctx, item.rect, 1.0, runs, paragraphs, *align, *valign, *autofit,
        );
        laid.height
    };

    let wide_h = measure(&wide_items[0]);
    let narrow_h = measure(&narrow_items[0]);
    assert!(
        narrow_h > wide_h * 2.0,
        "narrow width should wrap into more lines: wide_h={wide_h}, narrow_h={narrow_h}"
    );
}

#[test]
fn m93_t4_state_scale_applies_on_top_about_new_frame_centre() {
    let course = course_with(serde_json::json!([{
        "id": "shp",
        "name": "Shape",
        "frame": { "x": 100, "y": 100, "w": 100, "h": 50 },
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2E6F9E" },
        "states": [{
            "name": "scaled",
            "frame": { "x": 300, "y": 200, "w": 120, "h": 60 },
            "scale": 2.0
        }]
    }]));

    let object = &course.scenes[0].slides[0].objects[0];
    let items = compose_object_items(object, "scaled", None, None);
    assert_eq!(items.len(), 1);
    let r = items[0].rect;
    // New frame centre is (360, 230); scale 2.0 doubles size to (240, 120) around (360, 230).
    assert!((r.center().x - 360.0).abs() < 0.01);
    assert!((r.center().y - 230.0).abs() < 0.01);
    assert!((r.width() - 240.0).abs() < 0.01);
    assert!((r.height() - 120.0).abs() < 0.01);
}

#[test]
fn m93_t4_state_frame_composes_with_motion_path_offset() {
    let course = course_with(serde_json::json!([{
        "id": "shp",
        "name": "Shape",
        "frame": { "x": 100, "y": 100, "w": 100, "h": 50 },
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2E6F9E" },
        "states": [{
            "name": "moved",
            "frame": { "x": 400, "y": 300, "w": 220, "h": 80 }
        }]
    }]));

    let object = &course.scenes[0].slides[0].objects[0];
    let mut items = compose_object_items(object, "moved", None, None);
    let sample = ObjectSample {
        offset: (50.0, -20.0),
        ..ObjectSample::IDENTITY
    };
    apply_sample_to_items(&mut items, &sample);
    let r = items[0].rect;
    assert!((r.min.x - 450.0).abs() < 0.01);
    assert!((r.min.y - 280.0).abs() < 0.01);
    assert!((r.width() - 220.0).abs() < 0.01);
    assert!((r.height() - 80.0).abs() < 0.01);
}

#[test]
fn m93_t4_state_extras_follow_resolved_state_frame() {
    let course = course_with(serde_json::json!([{
        "id": "shp",
        "name": "Shape",
        "frame": { "x": 100, "y": 100, "w": 100, "h": 50 },
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2E6F9E" },
        "states": [{
            "name": "moved",
            "frame": { "x": 400, "y": 300, "w": 220, "h": 80 },
            "extras": [{
                "id": "badge",
                "frame": { "x": 10, "y": 20, "w": 30, "h": 30 },
                "kind": { "type": "shape", "shape": "ellipse", "fill": "#22C55E" }
            }]
        }]
    }]));

    let object = &course.scenes[0].slides[0].objects[0];
    let items = compose_object_items(object, "moved", None, None);
    assert_eq!(items.len(), 2);
    let extra = items[1].rect;
    assert!((extra.min.x - 410.0).abs() < 0.01);
    assert!((extra.min.y - 320.0).abs() < 0.01);
    assert!((extra.width() - 30.0).abs() < 0.01);
    assert!((extra.height() - 30.0).abs() < 0.01);
}

#[test]
fn m93_t4_state_transition_blends_frame_x_y_w_h() {
    let course = course_with(serde_json::json!([{
        "id": "btn",
        "name": "Button",
        "frame": { "x": 100, "y": 200, "w": 160, "h": 48 },
        "state_transition_ms": 200,
        "kind": { "type": "button", "label": "Go", "fill": "#2E6F9E" },
        "states": [{
            "name": "hover",
            "frame": { "x": 120, "y": 210, "w": 320, "h": 128 }
        }]
    }]));

    let mut player = Player::new(&course).expect("valid player");
    player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::new();

    // First sighting outside button: base frame.
    step_view(&ctx, &mut view, &player, (10.0, 10.0), 0.0);
    let btn_rect = |v: &SlideView| {
        v.last_items()
            .iter()
            .find(|i| i.hit == Hit::Object("btn".into()))
            .expect("btn item")
            .rect
    };
    assert!((btn_rect(&view).min.x - 100.0).abs() < 0.01);

    // Move onto button at t = 1.0 s: blend starts from base frame.
    step_view(&ctx, &mut view, &player, (150.0, 220.0), 1.0);
    assert!((btn_rect(&view).min.x - 100.0).abs() < 0.01);

    // At t = 1.1 s (50% of 200 ms), ease_out_cubic(0.5) == 0.875.
    step_view(&ctx, &mut view, &player, (150.0, 220.0), 1.1);
    let mid = btn_rect(&view);
    assert!((mid.min.x - 117.5).abs() < 0.5, "x={}", mid.min.x);
    assert!((mid.min.y - 208.75).abs() < 0.5, "y={}", mid.min.y);
    assert!((mid.width() - 300.0).abs() < 0.5, "w={}", mid.width());
    assert!((mid.height() - 118.0).abs() < 0.5, "h={}", mid.height());

    // At t = 1.2 s: blend finishes at target hover frame.
    step_view(&ctx, &mut view, &player, (150.0, 220.0), 1.2);
    let end = btn_rect(&view);
    assert!((end.min.x - 120.0).abs() < 0.01);
    assert!((end.min.y - 210.0).abs() < 0.01);
    assert!((end.width() - 320.0).abs() < 0.01);
    assert!((end.height() - 128.0).abs() < 0.01);
}

#[test]
fn m93_t4_focus_ring_and_access_tree_match_state_frame() {
    let course = course_with(serde_json::json!([{
        "id": "btn",
        "name": "Button",
        "frame": { "x": 100, "y": 200, "w": 160, "h": 48 },
        "initial_state": "moved",
        "kind": { "type": "button", "label": "Go", "fill": "#2E6F9E" },
        "states": [{
            "name": "moved",
            "frame": { "x": 400, "y": 300, "w": 220, "h": 80 }
        }]
    }]));

    let mut player = Player::new(&course).expect("valid player");
    player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::new();
    step_view(&ctx, &mut view, &player, (10.0, 10.0), 0.0);

    let items = view.last_items();
    let drawn = items
        .iter()
        .find(|i| i.hit == Hit::Object("btn".into()))
        .expect("btn item");
    assert!((drawn.rect.min.x - 400.0).abs() < 0.01);
    assert!((drawn.rect.min.y - 300.0).abs() < 0.01);
    assert!((drawn.rect.width() - 220.0).abs() < 0.01);
    assert!((drawn.rect.height() - 80.0).abs() < 0.01);

    let frame = PlayerFrame::new();
    let tree = build_access_tree(&player, &frame, items, false, false);
    let node = tree
        .nodes
        .iter()
        .find(|n| n.key == "object:s1:btn")
        .expect("btn access node");
    assert!((node.rect.min.x - 400.0).abs() < 0.01);
    assert!((node.rect.min.y - 300.0).abs() < 0.01);
    assert!((node.rect.width() - 220.0).abs() < 0.01);
    assert!((node.rect.height() - 80.0).abs() < 0.01);
}
