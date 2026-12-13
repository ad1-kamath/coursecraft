use coursecraft_course::{Course, Object, Value};
use coursecraft_logic::{Input, Player};
use egui::{Event, Key, Modifiers, Pos2, RawInput, Rect, vec2};

use crate::PlayerFrame;
use crate::access::{AccessRole, build_access_tree};
use crate::compose::{compose, compose_authoring_layers, compose_object, item_hit_test};
use crate::focus::{FocusManager, FocusTarget, focus_order_candidates};
use crate::layout::SlideTransform;
use crate::paint::{Highlight, paint_items};

fn hotspot_course(objects: serde_json::Value, triggers: serde_json::Value) -> Course {
    let raw = serde_json::json!({
        "schema_version": 1,
        "id": "m91-t1-hotspot",
        "title": "M91 T1 Hotspot",
        "slide_size": { "w": 960, "h": 540 },
        "variables": [
            { "name": "hit", "value": 0 }
        ],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": objects,
                "triggers": triggers
            }]
        }]
    });
    serde_json::from_value(raw).expect("valid hotspot course")
}

#[test]
fn m91_t1_oval_hotspot_hit_test_inside_and_outside() {
    let mut obj: Object = serde_json::from_value(serde_json::json!({
        "id": "hs-oval",
        "name": "Oval",
        "frame": { "x": 100, "y": 100, "w": 200, "h": 100 },
        "kind": { "type": "hotspot", "shape": "oval", "label": "Oval region" }
    }))
    .expect("valid oval hotspot");
    let item = compose_object(&obj, "normal").expect("hotspot composes");
    // Centre is inside.
    assert!(item_hit_test(&item, Pos2::new(200.0, 150.0)));
    // Bounding-box corner is outside the ellipse.
    assert!(!item_hit_test(&item, Pos2::new(105.0, 105.0)));

    // Rotate 90 degrees around centre (200, 150): the 200x100 oval becomes 100x200.
    // Point (200, 230) is 80 px below centre -> outside unrotated (ry=50), inside rotated (ry=100).
    // Point (280, 150) is 80 px right of centre -> inside unrotated (rx=100), outside rotated (rx=50).
    obj.rotation = 90.0;
    let rotated = compose_object(&obj, "normal").expect("rotated hotspot composes");
    assert!(item_hit_test(&rotated, Pos2::new(200.0, 230.0)));
    assert!(!item_hit_test(&rotated, Pos2::new(280.0, 150.0)));
}

#[test]
fn m91_t1_freeform_hotspot_hit_test_concave_polygon() {
    // L-shaped concave polygon normalized in 0..=1.
    let mut obj: Object = serde_json::from_value(serde_json::json!({
        "id": "hs-free",
        "name": "Freeform",
        "frame": { "x": 100, "y": 100, "w": 100, "h": 100 },
        "kind": {
            "type": "hotspot",
            "shape": "freeform",
            "points": [
                { "x": 0.0, "y": 0.0 },
                { "x": 0.4, "y": 0.0 },
                { "x": 0.4, "y": 0.6 },
                { "x": 1.0, "y": 0.6 },
                { "x": 1.0, "y": 1.0 },
                { "x": 0.0, "y": 1.0 }
            ],
            "label": "L region"
        }
    }))
    .expect("valid freeform hotspot");
    let item = compose_object(&obj, "normal").expect("freeform hotspot composes");
    // Vertical limb (x=120, y=120) hits.
    assert!(item_hit_test(&item, Pos2::new(120.0, 120.0)));
    // Horizontal limb (x=180, y=180) hits.
    assert!(item_hit_test(&item, Pos2::new(180.0, 180.0)));
    // Concave notch (x=180, y=120) misses.
    assert!(!item_hit_test(&item, Pos2::new(180.0, 120.0)));

    // Flip horizontally: vertical limb moves to the right (x=180, y=120), notch moves to (x=120, y=120).
    obj.flip_h = true;
    let flipped = compose_object(&obj, "normal").expect("flipped freeform hotspot composes");
    assert!(item_hit_test(&flipped, Pos2::new(180.0, 120.0)));
    assert!(!item_hit_test(&flipped, Pos2::new(120.0, 120.0)));
}

#[test]
fn m91_t1_hotspot_player_draws_nothing_until_focused_authoring_draws_hatch() {
    let course = hotspot_course(
        serde_json::json!([{
            "id": "hs1",
            "name": "Hotspot 1",
            "frame": { "x": 100, "y": 100, "w": 160, "h": 90 },
            "kind": {
                "type": "hotspot",
                "shape": "rect",
                "label": "Target Zone"
            }
        }]),
        serde_json::json!([]),
    );
    let slide = &course.scenes[0].slides[0];

    let mut player = Player::new(&course).expect("player");
    let _ = player.handle(&Input::Start);
    let play_items = compose(&player);
    assert_eq!(play_items.len(), 1);

    let ctx = egui::Context::default();
    let t = SlideTransform::fit(
        Rect::from_min_size(Pos2::ZERO, vec2(960.0, 540.0)),
        course.slide_size,
    )
    .expect("slide transform");

    // Play mode without focus: zero shapes emitted for the hotspot.
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960.0, 540.0))),
        ..Default::default()
    };
    let mut out = ctx.run_ui(raw.clone(), |ui| {
        paint_items(
            ui.painter(),
            &t,
            &play_items,
            Highlight::default(),
            None,
            None,
            None,
            (0.0, 0.0),
        );
    });
    out.textures_delta.clear();
    assert!(out.shapes.is_empty(), "play-mode hotspot must draw nothing");

    // Authoring mode: draws translucent fill, dashed outline, hatch lines, and label pill.
    let authoring_items = compose_authoring_layers(&course, slide, None, &[], false);
    let mut auth_out = ctx.run_ui(raw, |ui| {
        paint_items(
            ui.painter(),
            &t,
            &authoring_items,
            Highlight::default(),
            None,
            None,
            None,
            (0.0, 0.0),
        );
    });
    auth_out.textures_delta.clear();
    assert!(
        auth_out.shapes.len() >= 4,
        "authoring hotspot should emit fill, outline, hatch, and label shapes, got {}",
        auth_out.shapes.len()
    );

    // Keyboard focus in play mode draws a focus ring.
    let mut focus = FocusManager::default();
    let mut drawer_open = false;
    let tab_raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960.0, 540.0))),
        events: vec![Event::Key {
            key: Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        ..Default::default()
    };
    let mut focus_out = ctx.run_ui(tab_raw, |ui| {
        let _ = focus.update(ui, &player, false, false, &mut drawer_open, None);
        focus.paint(ui, &player, &play_items, Some(&t));
    });
    focus_out.textures_delta.clear();
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("hs1".to_owned()))
    );
    assert!(
        !focus_out.shapes.is_empty(),
        "focused hotspot must draw a focus ring"
    );
}

#[test]
fn m91_t1_hotspot_focus_order_keyboard_activate_and_access_tree() {
    let course = hotspot_course(
        serde_json::json!([{
            "id": "hs1",
            "name": "Hotspot 1",
            "frame": { "x": 120, "y": 80, "w": 200, "h": 120 },
            "kind": {
                "type": "hotspot",
                "shape": "oval",
                "label": "Open Details"
            }
        }]),
        serde_json::json!([{
            "when": { "event": "click", "object": "hs1" },
            "action": { "action": "set_variable", "variable": "hit", "op": "assign", "value": 1 }
        }]),
    );
    let slide = &course.scenes[0].slides[0];
    let candidates = focus_order_candidates(slide);
    assert!(
        candidates.iter().any(|c| c.id == "hs1" && !c.is_group),
        "hotspot must appear in focus_order_candidates"
    );

    let mut player = Player::new(&course).expect("player");
    let _ = player.handle(&Input::Start);
    let items = compose(&player);

    let ctx = egui::Context::default();
    let mut frame = PlayerFrame::new();
    let mut drawer_open = false;
    let tab = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960.0, 540.0))),
        events: vec![Event::Key {
            key: Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        ..Default::default()
    };
    let mut tab_out = ctx.run_ui(tab, |ui| {
        let _ = frame
            .focus_mut()
            .update(ui, &player, false, false, &mut drawer_open, None);
    });
    tab_out.textures_delta.clear();
    assert_eq!(
        frame.focus().focused(),
        Some(&FocusTarget::Object("hs1".to_owned()))
    );

    let enter = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960.0, 540.0))),
        events: vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        ..Default::default()
    };
    let mut emitted = Vec::new();
    let mut enter_out = ctx.run_ui(enter, |ui| {
        emitted = frame
            .focus_mut()
            .update(ui, &player, false, false, &mut drawer_open, None);
    });
    enter_out.textures_delta.clear();
    assert_eq!(
        emitted,
        vec![Input::Click {
            object: "hs1".to_owned()
        }]
    );
    for input in emitted {
        let _ = player.handle(&input);
    }
    assert_eq!(player.variable("hit"), Some(&Value::Number(1.0)));

    let tree = build_access_tree(&player, &frame, &items, false, false);
    let node = tree
        .nodes
        .iter()
        .find(|n| n.target == Some(FocusTarget::Object("hs1".to_owned())))
        .expect("hotspot node in access tree");
    assert_eq!(node.role, AccessRole::Button);
    assert_eq!(node.label, "Open Details");
    assert_eq!(
        node.rect,
        Rect::from_min_size(Pos2::new(120.0, 80.0), vec2(200.0, 120.0))
    );
}
