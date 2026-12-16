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

// ---------------------------------------------------------------------------
// S3: smooth state changes
// ---------------------------------------------------------------------------

fn smooth_button(ms: u32) -> serde_json::Value {
    let mut b = button(serde_json::json!([{
        "name": "hover",
        "scale": 2.0,
        "opacity": 0.5,
        "fill": "#C86400",
        "rotation": 90.0
    }]));
    b["state_transition_ms"] = serde_json::json!(ms);
    b
}

fn button_item(view: &SlideView) -> &crate::compose::DrawItem {
    view.last_items()
        .iter()
        .find(|i| i.hit == Hit::Object("btn".into()) && !i.is_state_extra)
        .expect("button item")
}

fn fill_of(item: &crate::compose::DrawItem) -> egui::Color32 {
    match &item.visual {
        crate::compose::Visual::Button { fill, .. } => *fill,
        other => panic!("not a button: {other:?}"),
    }
}

#[test]
fn state_transition_ms_is_clamped_when_read_and_omitted_at_zero() {
    let course = course_with(serde_json::json!([smooth_button(99_999)]));
    assert_eq!(
        course.scenes[0].slides[0].objects[0].state_transition_ms,
        2000
    );
    let json = serde_json::to_string(&course).expect("json");
    assert!(json.contains("\"state_transition_ms\":2000"));
    let course = course_with(serde_json::json!([button(serde_json::json!([]))]));
    assert_eq!(course.scenes[0].slides[0].objects[0].state_transition_ms, 0);
    assert!(
        !serde_json::to_string(&course)
            .expect("json")
            .contains("state_transition_ms")
    );
}

#[test]
fn hover_eases_scale_opacity_rotation_and_fill_over_the_transition() {
    let course = course_with(serde_json::json!([smooth_button(200)]));
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::new();
    frame(&ctx, &mut view, &player, (700.0, 500.0), 1.0);
    let rest_fill = fill_of(button_item(&view));
    assert_eq!(button_item(&view).anim.state_scale, 1.0);

    // The pointer enters: this frame still shows the resting look, and hover starts.
    let inputs = frame(&ctx, &mut view, &player, (180.0, 224.0), 2.0);
    assert!(inputs.iter().any(|i| matches!(i, Input::HoverStart { .. })));
    assert!((button_item(&view).anim.state_scale - 1.0).abs() < 1e-3);
    assert!((button_item(&view).opacity - 1.0).abs() < 1e-3);

    // Half way in time is 87.5 % of the way by the ease-out curve.
    frame(&ctx, &mut view, &player, (180.0, 224.0), 2.1);
    let mid = button_item(&view);
    assert!(
        (mid.anim.state_scale - 1.875).abs() < 1e-3,
        "{}",
        mid.anim.state_scale
    );
    assert!((mid.opacity - 0.5625).abs() < 1e-3);
    assert!((mid.rotation - 78.75).abs() < 0.01);
    assert!((mid.rect.width() - 160.0 * 1.875).abs() < 0.1);
    let mid_fill = fill_of(mid);
    assert_ne!(mid_fill, rest_fill);

    // After the duration the hover look is complete.
    frame(&ctx, &mut view, &player, (180.0, 224.0), 2.3);
    let done = button_item(&view);
    assert!((done.anim.state_scale - 2.0).abs() < 1e-3);
    assert!((done.opacity - 0.5).abs() < 1e-3);
    assert!((done.rotation - 90.0).abs() < 0.01);
}

#[test]
fn leaving_mid_blend_goes_on_from_the_current_look_without_a_jump() {
    let course = course_with(serde_json::json!([smooth_button(200)]));
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::new();
    frame(&ctx, &mut view, &player, (700.0, 500.0), 1.0);
    frame(&ctx, &mut view, &player, (180.0, 224.0), 2.0);
    frame(&ctx, &mut view, &player, (180.0, 224.0), 2.05);
    let before = button_item(&view).anim.state_scale;
    assert!(before > 1.0 && before < 2.0);
    // The pointer leaves in the same frame: the scale carries on from `before`, not from 2.
    let inputs = frame(&ctx, &mut view, &player, (700.0, 500.0), 2.05);
    assert!(inputs.iter().any(|i| matches!(i, Input::HoverEnd { .. })));
    let after = button_item(&view).anim.state_scale;
    assert!((after - before).abs() < 1e-3, "{before} -> {after}");
    // And it settles back to 1.
    frame(&ctx, &mut view, &player, (700.0, 500.0), 2.4);
    assert!((button_item(&view).anim.state_scale - 1.0).abs() < 1e-3);
}

#[test]
fn zero_transition_and_reduced_motion_change_at_once() {
    for (ms, reduced) in [(0u32, false), (200, true)] {
        let course = course_with(serde_json::json!([smooth_button(ms)]));
        let mut player = Player::new(&course).expect("player");
        player.handle(&Input::Start);
        let ctx = egui::Context::default();
        let mut view = SlideView::new();
        view.set_reduced_motion(reduced);
        frame(&ctx, &mut view, &player, (700.0, 500.0), 1.0);
        frame(&ctx, &mut view, &player, (180.0, 224.0), 2.0);
        let item = button_item(&view);
        assert!(
            (item.anim.state_scale - 2.0).abs() < 1e-3,
            "ms={ms} reduced={reduced}"
        );
        assert!((item.opacity - 0.5).abs() < 1e-3);
    }
}

#[test]
fn a_blend_keeps_repainting_until_it_settles() {
    let course = course_with(serde_json::json!([smooth_button(200)]));
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::new();
    frame(&ctx, &mut view, &player, (700.0, 500.0), 1.0);
    let repaint_after = |ctx: &egui::Context, view: &mut SlideView, pos: (f32, f32), t: f64| {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))),
            events: vec![Event::PointerMoved(egui::pos2(pos.0, pos.1))],
            time: Some(t),
            ..Default::default()
        };
        let out = ctx.run_ui(raw, |ui| {
            let _ = view.show(ui, &player, None);
        });
        out.viewport_output
            .values()
            .map(|v| v.repaint_delay)
            .min()
            .unwrap_or(std::time::Duration::MAX)
    };
    let _ = repaint_after(&ctx, &mut view, (180.0, 224.0), 2.0);
    let during = repaint_after(&ctx, &mut view, (180.0, 224.0), 2.05);
    assert_eq!(
        during,
        std::time::Duration::ZERO,
        "keeps repainting mid blend"
    );
}

#[test]
fn shifted_hover_holds_over_normal_frame() {
    let course = course_with(serde_json::json!([
        background(),
        button(serde_json::json!([
            {"name":"hover", "frame":{"x":140,"y":200,"w":160,"h":48}}
        ]))
    ]));
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::new();
    frame(&ctx, &mut view, &player, (700., 500.), 0.);
    for (time, x) in [(0.1, 110.), (0.2, 111.), (0.3, 290.)] {
        frame(&ctx, &mut view, &player, (x, 224.), time);
        assert_eq!(view.hovered_object(), Some("btn"));
    }
    frame(&ctx, &mut view, &player, (310., 224.), 0.4);
    assert_ne!(view.hovered_object(), Some("btn"));
}

#[test]
fn stationary_drag_does_not_accumulate_hover_offset() {
    let mut obj = button(serde_json::json!([
        {"name":"hover", "frame":{"x":110,"y":205,"w":160,"h":48}}
    ]));
    obj["drag"] = serde_json::json!({"targets":[],"return_on_miss":false});
    let course = course_with(serde_json::json!([obj]));
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::new();
    frame(&ctx, &mut view, &player, (700., 500.), 0.);
    let button_event = |pressed| Event::PointerButton {
        pos: egui::pos2(180., 224.),
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    for i in 1..=2 {
        frame(&ctx, &mut view, &player, (180., 224.), f64::from(i));
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.))),
            time: Some(f64::from(i) + 0.1),
            // Cross the click threshold, then release at the original press point.
            events: vec![
                button_event(true),
                Event::PointerMoved(egui::pos2(200., 224.)),
                button_event(false),
            ],
            ..Default::default()
        };
        let mut inputs = Vec::new();
        ctx.run_ui(raw, |ui| inputs = view.show(ui, &player, None))
            .drop_without_applying_deltas();
        assert!(
            inputs
                .iter()
                .any(|i| matches!(i, Input::ObjectDropped { .. })),
            "{inputs:?}"
        );
        for input in inputs {
            player.handle(&input);
        }
        let r = player.object_current_bounds("btn").unwrap();
        assert_eq!((r.x, r.y), (100., 200.));
    }
}

#[test]
fn mlowa_l2_down_frame_and_mid_tween_freeform_drag_do_not_drift() {
    let mut obj = button(serde_json::json!([
        {"name":"hover", "frame":{"x":112,"y":206,"w":160,"h":48}},
        {"name":"down", "frame":{"x":124,"y":214,"w":160,"h":48}}
    ]));
    obj["state_transition_ms"] = serde_json::json!(200);
    obj["drag"] = serde_json::json!({"targets":[],"return_on_miss":false});
    let course = course_with(serde_json::json!([obj]));
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::new();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.));
    let mut step = |events: Vec<Event>, time: f64, player: &mut Player<'_>| -> Vec<Input> {
        let raw = RawInput {
            screen_rect: Some(screen),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut inputs = Vec::new();
        ctx.run_ui(raw, |ui| inputs = view.show(ui, player, None))
            .drop_without_applying_deltas();
        for input in &inputs {
            player.handle(input);
        }
        inputs
    };

    step(
        vec![Event::PointerMoved(egui::pos2(700., 500.))],
        0.0,
        &mut player,
    );
    let press_pos = egui::pos2(180., 224.);
    for i in 1..=2 {
        let base_t = f64::from(i) * 2.0;
        // Start hover blend, advance 50 ms so tween is mid-flight, then press (engaging down).
        step(vec![Event::PointerMoved(press_pos)], base_t, &mut player);
        step(
            vec![Event::PointerMoved(press_pos)],
            base_t + 0.05,
            &mut player,
        );
        step(
            vec![Event::PointerButton {
                pos: press_pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            }],
            base_t + 0.1,
            &mut player,
        );
        step(
            vec![Event::PointerMoved(egui::pos2(200., 224.))],
            base_t + 0.15,
            &mut player,
        );
        let inputs = step(
            vec![Event::PointerButton {
                pos: press_pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }],
            base_t + 0.2,
            &mut player,
        );
        assert!(
            inputs
                .iter()
                .any(|i| matches!(i, Input::ObjectDropped { .. })),
            "expected ObjectDropped on release, got: {inputs:?}"
        );
        let r = player.object_current_bounds("btn").unwrap();
        assert_eq!((r.x, r.y), (100.0, 200.0));
    }
}

#[test]
fn mlowa_l2_question_drag_item_with_hover_down_frame_does_not_drift() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "c-mlowa-l2-q",
        "title": "L2 Question Drag",
        "slide_size": { "w": 1280, "h": 720 },
        "theme": { "accent": "#2E6F9E", "text": "#111111", "background": "#FFFFFF", "font": "Inter" },
        "scenes": [{
            "id": "sc",
            "title": "S",
            "slides": [{
                "id": "s1",
                "title": "One",
                "objects": [
                    {
                        "id": "target",
                        "frame": { "x": 250, "y": 100, "w": 500, "h": 400 },
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#DDDDDD" }
                    },
                    {
                        "id": "item",
                        "frame": { "x": 100, "y": 200, "w": 120, "h": 60 },
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2E6F9E" },
                        "states": [
                            { "name": "hover", "frame": { "x": 115, "y": 208, "w": 120, "h": 60 } },
                            { "name": "down", "frame": { "x": 125, "y": 216, "w": 120, "h": 60 } }
                        ]
                    }
                ],
                "question": {
                    "kind": "drag_drop",
                    "prompt": "Drop anywhere on target",
                    "choices": [],
                    "snap_to_center": false,
                    "drag_items": [{ "item": "item", "target": "target" }],
                    "drop_targets": ["target"]
                }
            }]
        }]
    }))
    .expect("valid course");
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::new();
    // Hold hover state on the drag item so its composed rect carries the shifted hover frame.
    view.set_keyboard_hover(Some("item"));
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.));
    let mut step = |events: Vec<Event>, time: f64, player: &mut Player<'_>| -> Vec<Input> {
        let raw = RawInput {
            screen_rect: Some(screen),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut inputs = Vec::new();
        ctx.run_ui(raw, |ui| inputs = view.show(ui, player, None))
            .drop_without_applying_deltas();
        for input in &inputs {
            player.handle(input);
        }
        inputs
    };

    step(vec![], 0.0, &mut player);
    // First drag: pick up item at its visible centre (175, 238) and drop at (460, 260) on target.
    let start = egui::pos2(175., 238.);
    let drop_pt = egui::pos2(460., 260.);
    let first_inputs = step(
        vec![
            Event::PointerMoved(start),
            Event::PointerButton {
                pos: start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
            Event::PointerMoved(drop_pt),
            Event::PointerButton {
                pos: drop_pt,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            },
        ],
        0.5,
        &mut player,
    );
    assert!(
        first_inputs
            .iter()
            .any(|i| matches!(i, Input::DragDropped { item, target: Some(t), .. } if item == "item" && t == "target")),
        "expected first DragDropped onto target, got: {first_inputs:?}"
    );
    let first = player.object_current_bounds("item").unwrap();

    // Second drag: pick up and release twice at the same drop position without creeping.
    for i in 1..=2 {
        let t = 1.0 + f64::from(i);
        step(vec![], t, &mut player);
        let visible_centre = egui::pos2(first.x + 15.0 + 60.0, first.y + 8.0 + 30.0);
        let inputs = step(
            vec![
                Event::PointerMoved(visible_centre),
                Event::PointerButton {
                    pos: visible_centre,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
                Event::PointerMoved(egui::pos2(visible_centre.x + 20.0, visible_centre.y)),
                Event::PointerButton {
                    pos: visible_centre,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                },
            ],
            t + 0.1,
            &mut player,
        );
        assert!(
            inputs
                .iter()
                .any(|i| matches!(i, Input::DragDropped { item, .. } if item == "item")),
            "expected DragDropped on iteration {i}, got: {inputs:?}"
        );
        let after = player.object_current_bounds("item").unwrap();
        assert_eq!(
            (after.x, after.y),
            (first.x, first.y),
            "item crept on drop iteration {i}"
        );
    }
}

#[test]
fn mlowa_l3_shrunk_hover_frame_holds_over_normal_and_yields_to_cover() {
    let cover = serde_json::json!({
        "id": "cover",
        "name": "Cover",
        "frame": { "x": 220, "y": 200, "w": 60, "h": 48 },
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#CC3333" }
    });
    let course = course_with(serde_json::json!([
        background(),
        button(serde_json::json!([
            {"name":"hover", "frame":{"x":140,"y":210,"w":80,"h":28}}
        ])),
        cover
    ]));
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::new();
    frame(&ctx, &mut view, &player, (700., 500.), 0.0);

    // Enter hover in the centre.
    frame(&ctx, &mut view, &player, (180., 224.), 0.1);
    assert_eq!(view.hovered_object(), Some("btn"));

    // Move into the uncovered left rim over background: stays hovered without HoverEnd.
    for (time, x) in [(0.2, 110.), (0.3, 112.)] {
        let inputs = frame(&ctx, &mut view, &player, (x, 224.), time);
        assert_eq!(view.hovered_object(), Some("btn"));
        assert!(
            !inputs
                .iter()
                .any(|i| matches!(i, Input::HoverEnd { object } if object == "btn")),
            "hover flickered in uncovered rim: {inputs:?}"
        );
    }

    // Move onto the cover shape drawn above btn's right rim: cover steals hover.
    frame(&ctx, &mut view, &player, (240., 224.), 0.4);
    assert_eq!(view.hovered_object(), Some("cover"));

    // Re-enter btn, then move outside normal frame: hover ends.
    frame(&ctx, &mut view, &player, (180., 224.), 0.5);
    assert_eq!(view.hovered_object(), Some("btn"));
    frame(&ctx, &mut view, &player, (90., 224.), 0.6);
    assert_ne!(view.hovered_object(), Some("btn"));
}

#[test]
fn mlowa_l3_rotated_hover_frame_holds_without_flicker() {
    let course = course_with(serde_json::json!([
        background(),
        button(serde_json::json!([
            {
                "name": "hover",
                "frame": { "x": 140, "y": 200, "w": 160, "h": 48 },
                "rotation": 45.0
            }
        ]))
    ]));
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::new();
    frame(&ctx, &mut view, &player, (700., 500.), 0.0);

    frame(&ctx, &mut view, &player, (110., 224.), 0.1);
    assert_eq!(view.hovered_object(), Some("btn"));
    for (time, x) in [(0.2, 110.), (0.3, 112.), (0.4, 115.)] {
        let inputs = frame(&ctx, &mut view, &player, (x, 224.), time);
        assert_eq!(view.hovered_object(), Some("btn"));
        assert!(
            !inputs
                .iter()
                .any(|i| matches!(i, Input::HoverEnd { object } if object == "btn")),
            "rotated hover frame flickered at x={x}: {inputs:?}"
        );
    }
}

#[test]
fn mlowa_l3_scroll_panel_child_hover_frame_holds_at_scrolled_position() {
    let mut child = button(serde_json::json!([
        {"name":"hover", "frame":{"x":150,"y":200,"w":160,"h":48}}
    ]));
    child["panel"] = serde_json::json!("panel");
    let panel = serde_json::json!({
        "id": "panel",
        "name": "Panel",
        "frame": { "x": 80, "y": 100, "w": 300, "h": 200 },
        "kind": { "type": "scroll_panel", "content_height": 500.0 }
    });
    let course = course_with(serde_json::json!([background(), panel, child]));
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);
    player.handle(&Input::PanelScrolled {
        object: "panel".into(),
        offset: 60.0,
    });

    let ctx = egui::Context::default();
    let mut view = SlideView::new();
    frame(&ctx, &mut view, &player, (700., 500.), 0.0);

    // Scrolled resting button sits at x=100..260, y=140..188.
    frame(&ctx, &mut view, &player, (110., 164.), 0.1);
    assert_eq!(view.hovered_object(), Some("btn"));
    for (time, x) in [(0.2, 110.), (0.3, 115.)] {
        let inputs = frame(&ctx, &mut view, &player, (x, 164.), time);
        assert_eq!(view.hovered_object(), Some("btn"));
        assert!(
            !inputs
                .iter()
                .any(|i| matches!(i, Input::HoverEnd { object } if object == "btn")),
            "scrolled hover frame flickered: {inputs:?}"
        );
    }

    // Moving to the old un-scrolled y (224) must NOT hold hover.
    frame(&ctx, &mut view, &player, (115., 224.), 0.4);
    assert_ne!(view.hovered_object(), Some("btn"));
}

#[test]
fn mlowa_l3_interactive_group_hover_frame_holds_over_resting_member() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "c-mlowa-l3-grp",
        "title": "L3 Interactive Group Hover Hold",
        "slide_size": { "w": 1280, "h": 720 },
        "theme": { "accent": "#2E6F9E", "text": "#111111", "background": "#FFFFFF", "font": "Inter" },
        "scenes": [{
            "id": "sc",
            "title": "S",
            "slides": [{
                "id": "s1",
                "title": "One",
                "groups": [{ "id": "g-btn", "name": "Group Button", "interactive": true }],
                "objects": [
                    background(),
                    {
                        "id": "m-rect",
                        "name": "Rect",
                        "group": "g-btn",
                        "frame": { "x": 100, "y": 200, "w": 160, "h": 48 },
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2E6F9E" },
                        "states": [
                            { "name": "hover", "frame": { "x": 150, "y": 200, "w": 160, "h": 48 } }
                        ]
                    }
                ]
            }]
        }]
    }))
    .expect("valid course");
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut view = SlideView::new();
    frame(&ctx, &mut view, &player, (700., 500.), 0.0);

    frame(&ctx, &mut view, &player, (110., 224.), 0.1);
    assert_eq!(view.hovered_object(), Some("g-btn"));
    for (time, x) in [(0.2, 110.), (0.3, 115.)] {
        let inputs = frame(&ctx, &mut view, &player, (x, 224.), time);
        assert_eq!(view.hovered_object(), Some("g-btn"));
        assert!(
            !inputs
                .iter()
                .any(|i| matches!(i, Input::HoverEnd { object } if object == "g-btn")),
            "interactive group hover flickered: {inputs:?}"
        );
    }
    frame(&ctx, &mut view, &player, (80., 224.), 0.4);
    assert_ne!(view.hovered_object(), Some("g-btn"));
}
