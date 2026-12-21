//! M93 T4: `StateDef.frame` runtime, render, hit-testing, focus, accessibility and transition tests.

use coursecraft_course::Course;
use coursecraft_logic::{Input, ObjectSample, Player};
use egui::{Event, Pos2, RawInput, Rect, vec2};

use crate::access::build_access_tree;
use crate::compose::{Hit, Visual, apply_sample_to_items, compose, compose_object_items};
use crate::focus::{FocusManager, FocusTarget, hotspot_choice_point, hotspot_frame};
use crate::layout::SlideTransform;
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

fn key_event(key: egui::Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

fn focus_step(
    ctx: &egui::Context,
    focus: &mut FocusManager,
    player: &Player<'_>,
    items: &[crate::compose::DrawItem],
    transform: Option<&SlideTransform>,
    events: Vec<Event>,
) -> Vec<Input> {
    let mut drawer = false;
    let mut inputs = Vec::new();
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(raw, |ui| {
        inputs = focus.update(ui, player, false, false, &mut drawer, None);
        focus.paint(ui, player, items, transform);
    });
    out.textures_delta.clear();
    inputs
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
    let expected = Rect::from_min_size(egui::pos2(400.0, 300.0), vec2(220.0, 80.0));
    assert!((drawn.rect.min.x - expected.min.x).abs() < 0.01);
    assert!((drawn.rect.min.y - expected.min.y).abs() < 0.01);
    assert!((drawn.rect.width() - expected.width()).abs() < 0.01);
    assert!((drawn.rect.height() - expected.height()).abs() < 0.01);

    // Keyboard focus ring draws around the composed state-frame rect.
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
    let transform = SlideTransform::fit(screen, course.slide_size).expect("fit");
    let mut focus = FocusManager::new();
    let _ = focus_step(
        &ctx,
        &mut focus,
        &player,
        items,
        Some(&transform),
        vec![key_event(egui::Key::Tab)],
    );
    assert_eq!(focus.focused(), Some(&FocusTarget::Object("btn".into())));
    let ring = focus.ring_rect().expect("focus ring painted");
    let expected_screen = transform.to_screen_rect(expected);
    assert!(
        (ring.min.x - expected_screen.min.x).abs() < 0.5
            && (ring.min.y - expected_screen.min.y).abs() < 0.5
            && (ring.max.x - expected_screen.max.x).abs() < 0.5
            && (ring.max.y - expected_screen.max.y).abs() < 0.5,
        "expected focus ring {expected_screen:?}, got {ring:?}"
    );

    // Accessibility tree matches state frame both with composed items and via fallback (&[]).
    let frame = PlayerFrame::new();
    for slice in [items, &[][..]] {
        let tree = build_access_tree(&player, &frame, slice, false, false);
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
}

#[test]
fn m93_t4_focus_hotspot_and_keyboard_drop_use_state_frame() {
    // 1. Hotspot image shifted via StateDef.frame.
    let hotspot_course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "c-m93-hotspot",
        "title": "Hotspot State Frame",
        "slide_size": { "w": 1280, "h": 720 },
        "theme": { "accent": "#2E6F9E", "text": "#111111", "background": "#FFFFFF", "font": "Inter" },
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1",
            "title": "Hotspot",
            "objects": [{
                "id": "img",
                "name": "Diagram",
                "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 200.0 },
                "initial_state": "shifted",
                "kind": { "type": "image", "src": "a.png", "alt": "Diagram" },
                "states": [{
                    "name": "shifted",
                    "frame": { "x": 300.0, "y": 100.0, "w": 400.0, "h": 300.0 }
                }]
            }],
            "question": {
                "kind": "hotspot",
                "prompt": "Pick",
                "choices": [],
                "hotspot_image": "img",
                "markers": 1,
                "regions": [{
                    "id": "r1",
                    "shape": "rect",
                    "x": 660.0,
                    "y": 150.0,
                    "w": 100.0,
                    "h": 100.0,
                    "correct": true,
                    "label": "Right edge"
                }]
            }
        }] }]
    }))
    .expect("valid hotspot course");
    let mut hp = Player::new(&hotspot_course).expect("valid player");
    hp.handle(&Input::Start);
    let hrect = hotspot_frame(&hp).expect("hotspot frame");
    assert!((hrect.min.x - 300.0).abs() < 0.01);
    assert!((hrect.min.y - 100.0).abs() < 0.01);
    assert!((hrect.width() - 400.0).abs() < 0.01);
    assert!((hrect.height() - 300.0).abs() < 0.01);
    let q = hp
        .current_slide()
        .expect("slide")
        .question
        .as_ref()
        .expect("question");
    let r1 = &q.regions[0];
    // Region centre (710, 200) lies just outside the shifted image's right edge (700),
    // so hotspot_choice_point must pick an inset point inside [300..700].
    assert!(r1.center().0 > 700.0);
    let pt = hotspot_choice_point(&hp, q, r1).expect("hotspot point");
    assert!(r1.contains_point(pt.0, pt.1));
    assert!(pt.0 >= 300.0 && pt.0 <= 700.0, "pt={pt:?}");

    // 2. Keyboard drag-and-drop uses resolved state frames for both card and target.
    let drag_course = course_with(serde_json::json!([
        {
            "id": "card",
            "name": "Card",
            "frame": { "x": 10.0, "y": 10.0, "w": 80.0, "h": 40.0 },
            "initial_state": "resized",
            "drag": { "targets": ["bin"] },
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
            "states": [{
                "name": "resized",
                "frame": { "x": 20.0, "y": 20.0, "w": 120.0, "h": 60.0 }
            }]
        },
        {
            "id": "bin",
            "name": "Bin",
            "frame": { "x": 100.0, "y": 100.0, "w": 100.0, "h": 100.0 },
            "initial_state": "moved",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
            "states": [{
                "name": "moved",
                "frame": { "x": 500.0, "y": 300.0, "w": 200.0, "h": 100.0 }
            }]
        }
    ]));
    let mut dp = Player::new(&drag_course).expect("valid drag player");
    dp.handle(&Input::Start);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    let _ = focus_step(
        &ctx,
        &mut focus,
        &dp,
        &[],
        None,
        vec![key_event(egui::Key::Tab)],
    );
    assert_eq!(focus.focused(), Some(&FocusTarget::Object("card".into())));
    let pick = focus_step(
        &ctx,
        &mut focus,
        &dp,
        &[],
        None,
        vec![key_event(egui::Key::Space)],
    );
    assert_eq!(
        pick,
        vec![Input::DragOver {
            item: "card".into(),
            target: Some("bin".into()),
        }]
    );
    let dropped = focus_step(
        &ctx,
        &mut focus,
        &dp,
        &[],
        None,
        vec![key_event(egui::Key::Space)],
    );
    // Bin state centre is (600, 350); card state size is (120, 60) -> drop at (540, 320).
    assert_eq!(
        dropped,
        vec![Input::ObjectDropped {
            object: "card".into(),
            x: 540.0,
            y: 320.0,
        }]
    );
}

#[test]
fn m93_t4_scroll_panel_state_frame_updates_child_clip_and_scroll_clamp() {
    let course = course_with(serde_json::json!([
        {
            "id": "panel",
            "name": "Panel",
            "frame": { "x": 40.0, "y": 40.0, "w": 300.0, "h": 200.0 },
            "initial_state": "tall",
            "kind": { "type": "scroll_panel", "content_height": 600.0 },
            "states": [{
                "name": "tall",
                "frame": { "x": 120.0, "y": 80.0, "w": 360.0, "h": 450.0 }
            }]
        },
        {
            "id": "child",
            "name": "Child",
            "panel": "panel",
            "frame": { "x": 140.0, "y": 100.0, "w": 120.0, "h": 40.0 },
            "kind": { "type": "button", "label": "Inside", "fill": "#2E6F9E" }
        }
    ]));

    let mut player = Player::new(&course).expect("valid player");
    player.handle(&Input::Start);

    // Child clip_rect must match the panel's active state frame (120, 80, 360, 450).
    let items = compose(&player);
    let child = items
        .iter()
        .find(|i| i.hit == Hit::Object("child".into()))
        .expect("child item");
    let clip = child.clip_rect.expect("child clip rect");
    assert!((clip.min.x - 120.0).abs() < 0.01, "clip={clip:?}");
    assert!((clip.min.y - 80.0).abs() < 0.01, "clip={clip:?}");
    assert!((clip.width() - 360.0).abs() < 0.01, "clip={clip:?}");
    assert!((clip.height() - 450.0).abs() < 0.01, "clip={clip:?}");

    // Keyboard End on the focused ScrollPanel clamps to content_height - state_h = 150.
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    let _ = focus_step(
        &ctx,
        &mut focus,
        &player,
        &items,
        None,
        vec![key_event(egui::Key::Tab)],
    );
    assert_eq!(focus.focused(), Some(&FocusTarget::Object("panel".into())));
    let scrolled = focus_step(
        &ctx,
        &mut focus,
        &player,
        &items,
        None,
        vec![key_event(egui::Key::End)],
    );
    assert_eq!(
        scrolled,
        vec![Input::PanelScrolled {
            object: "panel".into(),
            offset: 150.0,
        }]
    );

    // Runtime Input::PanelScrolled also clamps to 150.0 (not base 400.0).
    player.handle(&Input::PanelScrolled {
        object: "panel".into(),
        offset: 500.0,
    });
    assert!((player.panel_offset("panel") - 150.0).abs() < 0.01);
}

#[test]
fn m93_t4_interactive_group_access_fallback_and_pre_start_frame_parity() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "c-m93-group",
        "title": "Group Fallback & Pre-start",
        "slide_size": { "w": 1280, "h": 720 },
        "theme": { "accent": "#2E6F9E", "text": "#111111", "background": "#FFFFFF", "font": "Inter" },
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1",
            "title": "One",
            "groups": [{
                "id": "grp",
                "name": "Card Group",
                "interactive": true,
                "initial_state": "moved"
            }],
            "objects": [
                {
                    "id": "solo",
                    "name": "Solo",
                    "frame": { "x": 20.0, "y": 20.0, "w": 60.0, "h": 40.0 },
                    "initial_state": "shifted",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#2E6F9E" },
                    "states": [{
                        "name": "shifted",
                        "frame": { "x": 250.0, "y": 150.0, "w": 140.0, "h": 70.0 }
                    }]
                },
                {
                    "id": "m1",
                    "name": "Member",
                    "group": "grp",
                    "frame": { "x": 10.0, "y": 10.0, "w": 50.0, "h": 50.0 },
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#2E6F9E" },
                    "states": [{
                        "name": "moved",
                        "frame": { "x": 300.0, "y": 200.0, "w": 180.0, "h": 90.0 }
                    }]
                }
            ]
        }] }]
    }))
    .expect("valid course");

    let mut player = Player::new(&course).expect("valid player");

    // Pre-Start parity: Player::object_current_bounds and compose agree on initial_state frame.
    let pre_bounds = player
        .object_current_bounds("solo")
        .expect("pre-start bounds");
    let pre_items = compose(&player);
    let pre_item = pre_items
        .iter()
        .find(|i| i.hit == Hit::Object("solo".into()))
        .expect("pre-start solo item");
    assert!((pre_bounds.x - 250.0).abs() < 0.01);
    assert!((pre_bounds.y - 150.0).abs() < 0.01);
    assert!((pre_bounds.w - 140.0).abs() < 0.01);
    assert!((pre_bounds.h - 70.0).abs() < 0.01);
    assert!((pre_item.rect.min.x - 250.0).abs() < 0.01);
    assert!((pre_item.rect.min.y - 150.0).abs() < 0.01);
    assert!((pre_item.rect.width() - 140.0).abs() < 0.01);
    assert!((pre_item.rect.height() - 70.0).abs() < 0.01);

    // Interactive group access fallback (items = &[]) uses member's resolved state frame.
    player.handle(&Input::Start);
    let frame = PlayerFrame::new();
    let tree = build_access_tree(&player, &frame, &[], false, false);
    let node = tree
        .nodes
        .iter()
        .find(|n| n.key == "group:s1:grp")
        .expect("group access node");
    assert!((node.rect.min.x - 300.0).abs() < 0.01);
    assert!((node.rect.min.y - 200.0).abs() < 0.01);
    assert!((node.rect.width() - 180.0).abs() < 0.01);
    assert!((node.rect.height() - 90.0).abs() < 0.01);
}

#[test]
fn m93_t4_drag_drop_label_avoidance_uses_target_state_frame() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "c-m93-dd-label",
        "title": "DragDrop Label",
        "slide_size": { "w": 1280, "h": 720 },
        "theme": { "accent": "#2E6F9E", "text": "#111111", "background": "#FFFFFF", "font": "Inter" },
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1",
            "title": "Drag",
            "objects": [
                {
                    "id": "target",
                    "name": "Target",
                    "frame": { "x": 50.0, "y": 50.0, "w": 120.0, "h": 80.0 },
                    "initial_state": "moved",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#CBD5E1" },
                    "states": [{
                        "name": "moved",
                        "frame": { "x": 500.0, "y": 300.0, "w": 180.0, "h": 100.0 }
                    }]
                },
                {
                    "id": "lbl",
                    "name": "Label",
                    "frame": { "x": 520.0, "y": 330.0, "w": 120.0, "h": 30.0 },
                    "kind": { "type": "text", "text": "Drop here" }
                },
                {
                    "id": "item",
                    "name": "Item",
                    "frame": { "x": 510.0, "y": 320.0, "w": 140.0, "h": 50.0 },
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#2E6F9E" }
                }
            ],
            "question": {
                "kind": "drag_drop",
                "prompt": "Match",
                "choices": [],
                "drag_items": [{ "item": "item", "target": "target" }],
                "drop_targets": ["target"]
            }
        }] }]
    }))
    .expect("valid drag drop course");

    let mut player = Player::new(&course).expect("valid player");
    player.handle(&Input::Start);
    let items = compose(&player);

    // Because `target` moved to (500, 300, 180, 100), `lbl` overlaps both `target` and `item`,
    // so label avoidance must relocate `lbl` above the target (y < 300) and turn its hit into Hit::None.
    let moved_label = items
        .iter()
        .find(|i| matches!(&i.visual, Visual::Text { runs, .. } if runs.iter().any(|r| r.text == "Drop here")))
        .expect("label draw item");
    assert_eq!(moved_label.hit, Hit::None);
    assert!(
        moved_label.rect.max.y <= 300.0,
        "expected label moved above state-frame target, got {:?}",
        moved_label.rect
    );
}

/// A passage with the drop targets laid over its blanks is not a target's label:
/// it keeps its place and its look when an item lands on a target.
#[test]
fn a_passage_under_the_drop_targets_never_moves() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "c-dd-passage",
        "title": "Passage",
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1",
            "title": "Drag",
            "objects": [
                { "id": "passage", "name": "Passage",
                  "frame": { "x": 60.0, "y": 140.0, "w": 900.0, "h": 340.0 },
                  "kind": { "type": "text", "text": "One ____ two" } },
                { "id": "blank", "name": "Blank",
                  "frame": { "x": 500.0, "y": 150.0, "w": 160.0, "h": 40.0 },
                  "kind": { "type": "shape", "shape": "rectangle", "fill": "#F2F2F2" } },
                { "id": "word", "name": "Word",
                  "frame": { "x": 80.0, "y": 540.0, "w": 160.0, "h": 40.0 },
                  "kind": { "type": "shape", "shape": "rectangle", "fill": "#FFFFFF" } }
            ],
            "question": { "kind": "drag_drop", "prompt": "", "choices": [],
                "drag_items": [{ "item": "word", "target": "blank" }],
                "drop_targets": ["blank"] }
        }] }]
    }))
    .expect("valid course");
    let mut player = Player::new(&course).expect("valid player");
    player.handle(&Input::Start);
    let passage = |player: &Player<'_>| {
        compose(player)
            .into_iter()
            .find(|i| matches!(&i.hit, Hit::Object(id) if id == "passage"))
            .map(|i| i.rect)
    };
    let before = passage(&player);
    assert!(before.is_some());
    player.handle(&Input::DragDropped {
        item: "word".into(),
        target: Some("blank".into()),
        x: 500.0,
        y: 150.0,
    });
    assert_eq!(passage(&player), before);
}
