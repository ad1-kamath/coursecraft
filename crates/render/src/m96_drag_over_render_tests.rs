//! M96 T8 render tests: pointer and keyboard `drag_over` driving `Player`.

use coursecraft_course::Course;
use coursecraft_logic::Player;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, vec2};

use crate::compose::{DrawItem, Hit, Visual};
use crate::layout::SlideTransform;
use crate::player_frame::PlayerFrame;
use crate::view::SlideView;

fn drag_drop_course() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-m96-t8-render",
            "title": "M96 T8 Render",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Drag Slide",
                    "objects": [
                        {
                            "id": "item1",
                            "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 80.0 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#224488" },
                            "states": [
                                { "name": "drop_correct", "fill": "#11AA44" },
                                { "name": "drop_incorrect", "fill": "#AA2222" }
                            ]
                        },
                        {
                            "id": "targetA",
                            "frame": { "x": 400.0, "y": 100.0, "w": 160.0, "h": 120.0 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#CCCCCC" },
                            "states": [
                                { "name": "drag_over", "fill": "#FFCC00" }
                            ]
                        },
                        {
                            "id": "targetB",
                            "frame": { "x": 700.0, "y": 100.0, "w": 160.0, "h": 120.0 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#DDDDDD" },
                            "states": [
                                { "name": "drag_over", "fill": "#00CCFF" }
                            ]
                        }
                    ],
                    "question": {
                        "kind": "drag_drop",
                        "prompt": "Drag item1 to targetA",
                        "choices": [],
                        "drag_items": [{ "item": "item1", "target": "targetA" }],
                        "drop_targets": ["targetA", "targetB"]
                    }
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid drag-drop course")
}

fn shape_fill(items: &[DrawItem], obj_id: &str) -> egui::Color32 {
    items
        .iter()
        .find_map(|item| match (&item.hit, &item.visual) {
            (Hit::Object(id) | Hit::DragItem(id), Visual::Shape { fill, .. }) if id == obj_id => {
                Some(*fill)
            }
            _ => None,
        })
        .expect("shape in composed items")
}

fn hex(h: &str) -> egui::Color32 {
    crate::parse_color(&coursecraft_course::Color(h.to_owned())).expect("valid color")
}

#[test]
fn m96_t8_pointer_drag_emits_drag_over_enter_switch_leave_and_drop() {
    let course = drag_drop_course();
    let mut player = Player::new(&course).expect("player");
    player.handle(&coursecraft_logic::Input::Start);

    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    let mut view = SlideView::new();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
    let t = SlideTransform::fit(screen, course.slide_size).expect("transform");
    let mut time = 0.0_f64;

    let mut step = |events: Vec<Event>, player: &mut Player<'_>| -> Vec<DrawItem> {
        time += 0.05;
        let raw = RawInput {
            screen_rect: Some(screen),
            events,
            time: Some(time),
            ..Default::default()
        };
        let mut inputs = Vec::new();
        let out = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    inputs = view.show(ui, player, None);
                });
        });
        out.drop_without_applying_deltas();
        for input in &inputs {
            player.handle(input);
        }
        view.last_items().to_vec()
    };

    let items = step(vec![], &mut player);
    assert_eq!(shape_fill(&items, "targetA"), hex("#CCCCCC"));
    assert_eq!(shape_fill(&items, "targetB"), hex("#DDDDDD"));

    // Press on item1 centre (160, 140).
    let item_pos = t.to_screen_pos(Pos2::new(160.0, 140.0));
    step(
        vec![
            Event::PointerMoved(item_pos),
            Event::PointerButton {
                pos: item_pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
        &mut player,
    );

    // Move onto targetA centre (480, 160).
    let a_pos = t.to_screen_pos(Pos2::new(480.0, 160.0));
    step(vec![Event::PointerMoved(a_pos)], &mut player);
    assert_eq!(player.object_state("targetA"), Some("drag_over"));
    assert_eq!(player.object_state("targetB"), Some("normal"));
    let items = step(vec![], &mut player);
    assert_eq!(shape_fill(&items, "targetA"), hex("#FFCC00"));

    // Switch directly to targetB centre (780, 160).
    let b_pos = t.to_screen_pos(Pos2::new(780.0, 160.0));
    step(vec![Event::PointerMoved(b_pos)], &mut player);
    assert_eq!(player.object_state("targetA"), Some("normal"));
    assert_eq!(player.object_state("targetB"), Some("drag_over"));
    let items = step(vec![], &mut player);
    assert_eq!(shape_fill(&items, "targetA"), hex("#CCCCCC"));
    assert_eq!(shape_fill(&items, "targetB"), hex("#00CCFF"));

    // Move outside all targets (250, 500).
    let out_pos = t.to_screen_pos(Pos2::new(250.0, 500.0));
    step(vec![Event::PointerMoved(out_pos)], &mut player);
    assert_eq!(player.object_state("targetA"), Some("normal"));
    assert_eq!(player.object_state("targetB"), Some("normal"));

    // Move back onto targetA and release -> targetA returns to normal, item1 takes drop_correct.
    step(vec![Event::PointerMoved(a_pos)], &mut player);
    assert_eq!(player.object_state("targetA"), Some("drag_over"));
    step(
        vec![
            Event::PointerMoved(a_pos),
            Event::PointerButton {
                pos: a_pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ],
        &mut player,
    );
    assert_eq!(player.object_state("targetA"), Some("normal"));
    assert_eq!(player.object_state("item1"), Some("drop_correct"));
}

#[test]
fn m96_t8_keyboard_drag_drives_drag_over_and_cancels_on_escape() {
    let course = drag_drop_course();
    let mut player = Player::new(&course).expect("player");
    player.handle(&coursecraft_logic::Input::Start);

    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    let mut frame = PlayerFrame::new();
    let mut view = SlideView::new();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
    let mut time = 0.0_f64;

    let mut step = |events: Vec<Event>, player: &mut Player<'_>| {
        time += 0.1;
        let raw = RawInput {
            screen_rect: Some(screen),
            events,
            time: Some(time),
            ..Default::default()
        };
        let mut inputs = Vec::new();
        let out = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    let fo = frame.show(ui, player, &mut view, None);
                    inputs = fo.inputs;
                });
        });
        out.drop_without_applying_deltas();
        for input in &inputs {
            player.handle(input);
        }
    };

    let key = |k: Key| Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };

    // Settle transition and reveal keyboard focus ring on item1.
    for _ in 0..8 {
        step(vec![], &mut player);
    }
    step(vec![key(Key::Tab)], &mut player);

    // Space picks up item1 -> targetA enters drag_over.
    step(vec![key(Key::Space)], &mut player);
    assert_eq!(player.object_state("targetA"), Some("drag_over"));
    assert_eq!(player.object_state("targetB"), Some("normal"));

    // ArrowRight moves to targetB -> targetA returns to normal, targetB enters drag_over.
    step(vec![key(Key::ArrowRight)], &mut player);
    assert_eq!(player.object_state("targetA"), Some("normal"));
    assert_eq!(player.object_state("targetB"), Some("drag_over"));

    // Escape cancels drag -> targetB returns to normal.
    step(vec![key(Key::Escape)], &mut player);
    assert_eq!(player.object_state("targetA"), Some("normal"));
    assert_eq!(player.object_state("targetB"), Some("normal"));
}

#[test]
fn m96_t8_pointer_repress_during_drag_clears_drag_over() {
    let course = drag_drop_course();
    let mut player = Player::new(&course).expect("player");
    player.handle(&coursecraft_logic::Input::Start);

    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    let mut view = SlideView::new();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
    let t = SlideTransform::fit(screen, course.slide_size).expect("transform");
    let mut time = 0.0_f64;

    let mut step = |events: Vec<Event>,
                    player: &mut Player<'_>|
     -> (Vec<coursecraft_logic::Input>, Vec<DrawItem>) {
        time += 0.05;
        let raw = RawInput {
            screen_rect: Some(screen),
            events,
            time: Some(time),
            ..Default::default()
        };
        let mut inputs = Vec::new();
        let out = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    inputs = view.show(ui, player, None);
                });
        });
        out.drop_without_applying_deltas();
        for input in &inputs {
            player.handle(input);
        }
        (inputs, view.last_items().to_vec())
    };

    step(vec![], &mut player);

    // Press item1 and move onto targetA.
    let item_pos = t.to_screen_pos(Pos2::new(160.0, 140.0));
    let a_pos = t.to_screen_pos(Pos2::new(480.0, 160.0));
    step(
        vec![
            Event::PointerMoved(item_pos),
            Event::PointerButton {
                pos: item_pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            Event::PointerMoved(a_pos),
        ],
        &mut player,
    );
    assert_eq!(player.object_state("targetA"), Some("drag_over"));
    let (_, items) = step(vec![], &mut player);
    assert_eq!(shape_fill(&items, "targetA"), hex("#FFCC00"));

    // Simulate a missed release / PointerGone followed by a fresh primary press on empty slide space.
    let empty_pos = t.to_screen_pos(Pos2::new(50.0, 500.0));
    let (inputs, _) = step(
        vec![Event::PointerButton {
            pos: empty_pos,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }],
        &mut player,
    );
    assert!(
        inputs.contains(&coursecraft_logic::Input::DragOver {
            item: "item1".to_owned(),
            target: None,
        }),
        "fresh primary press during active drag must clear drag_over, got: {inputs:?}"
    );
    assert_eq!(player.object_state("targetA"), Some("normal"));
    let (_, items) = step(vec![], &mut player);
    assert_eq!(shape_fill(&items, "targetA"), hex("#CCCCCC"));
}

#[test]
fn m96_t8_freeform_draggable_object_drag_over_threshold_enter_leave_drop() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-m96-t8-freeform",
            "title": "M96 T8 Freeform Drag",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Freeform Slide",
                    "objects": [
                        {
                            "id": "targetA",
                            "frame": { "x": 400.0, "y": 100.0, "w": 200.0, "h": 140.0 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#CCCCCC" },
                            "states": [
                                { "name": "drag_over", "fill": "#FFCC00",
                                  "frame": { "x": 400.0, "y": 100.0, "w": 300.0, "h": 140.0 } }
                            ]
                        },
                        {
                            "id": "dragObj",
                            "frame": { "x": 420.0, "y": 130.0, "w": 80.0, "h": 60.0 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#224488" },
                            "drag": { "targets": ["targetA"] }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid freeform drag course");

    let mut player = Player::new(&course).expect("player");
    player.handle(&coursecraft_logic::Input::Start);

    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    let mut view = SlideView::new();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
    let t = SlideTransform::fit(screen, course.slide_size).expect("transform");
    let mut time = 0.0_f64;

    let mut step = |events: Vec<Event>,
                    player: &mut Player<'_>|
     -> (Vec<coursecraft_logic::Input>, Vec<DrawItem>) {
        time += 0.05;
        let raw = RawInput {
            screen_rect: Some(screen),
            events,
            time: Some(time),
            ..Default::default()
        };
        let mut inputs = Vec::new();
        let out = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    inputs = view.show(ui, player, None);
                });
        });
        out.drop_without_applying_deltas();
        for input in &inputs {
            player.handle(input);
        }
        (inputs, view.last_items().to_vec())
    };

    step(vec![], &mut player);

    // Press on dragObj centre (460, 160), already overlapping targetA.
    let start_pos = t.to_screen_pos(Pos2::new(460.0, 160.0));
    // Move <= 3 px: must not enter drag_over yet (still within click threshold).
    let tiny_move = t.to_screen_pos(Pos2::new(462.0, 160.0));
    step(
        vec![
            Event::PointerMoved(start_pos),
            Event::PointerButton {
                pos: start_pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            Event::PointerMoved(tiny_move),
        ],
        &mut player,
    );
    assert_eq!(player.object_state("targetA"), Some("normal"));

    // Move > 3 px while still over targetA -> enters drag_over and renders highlight fill.
    let over_pos = t.to_screen_pos(Pos2::new(475.0, 160.0));
    step(vec![Event::PointerMoved(over_pos)], &mut player);
    assert_eq!(player.object_state("targetA"), Some("drag_over"));
    let (_, items) = step(vec![], &mut player);
    assert_eq!(shape_fill(&items, "targetA"), hex("#FFCC00"));

    // The centre can leave the normal frame while still inside the drawn highlight.
    let grown = t.to_screen_pos(Pos2::new(650.0, 160.0));
    step(vec![Event::PointerMoved(grown)], &mut player);
    assert_eq!(player.object_state("targetA"), Some("drag_over"));

    // Move outside targetA -> leaves drag_over.
    let out_pos = t.to_screen_pos(Pos2::new(150.0, 450.0));
    step(vec![Event::PointerMoved(out_pos)], &mut player);
    assert_eq!(player.object_state("targetA"), Some("normal"));
    let (_, items) = step(vec![], &mut player);
    assert_eq!(shape_fill(&items, "targetA"), hex("#CCCCCC"));

    // Re-enter targetA and drop -> ObjectDropped clears drag_over back to normal.
    step(vec![Event::PointerMoved(over_pos)], &mut player);
    assert_eq!(player.object_state("targetA"), Some("drag_over"));
    let (inputs, _) = step(
        vec![
            Event::PointerMoved(over_pos),
            Event::PointerButton {
                pos: over_pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ],
        &mut player,
    );
    assert!(
        inputs
            .iter()
            .any(|i| matches!(i, coursecraft_logic::Input::ObjectDropped { object, .. } if object == "dragObj")),
        "expected ObjectDropped on release, got: {inputs:?}"
    );
    assert_eq!(player.object_state("targetA"), Some("normal"));
}

#[test]
fn mlowa_l5_freeform_self_target_skipped_by_pointer_and_keyboard_drag() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-mlowa-l5",
            "title": "Mlowa L5 Self Target",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Freeform Slide",
                    "objects": [
                        {
                            "id": "dragObj",
                            "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 60.0 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#224488" },
                            "states": [
                                { "name": "drag_over", "fill": "#FF5500" }
                            ],
                            "drag": { "targets": ["dragObj", "targetA"], "return_on_miss": false }
                        },
                        {
                            "id": "targetA",
                            "frame": { "x": 400.0, "y": 100.0, "w": 160.0, "h": 120.0 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#CCCCCC" },
                            "states": [
                                { "name": "drag_over", "fill": "#FFCC00" }
                            ]
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid JSON course");

    // (a) Pointer drag over itself emits no DragOver to self and only drops onto targetA.
    let mut player = Player::new(&course).expect("player");
    player.handle(&coursecraft_logic::Input::Start);

    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    let mut view = SlideView::new();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
    let t = SlideTransform::fit(screen, course.slide_size).expect("transform");
    let mut time = 0.0_f64;

    let mut step_view =
        |events: Vec<Event>, player: &mut Player<'_>| -> Vec<coursecraft_logic::Input> {
            time += 0.05;
            let raw = RawInput {
                screen_rect: Some(screen),
                events,
                time: Some(time),
                ..Default::default()
            };
            let mut inputs = Vec::new();
            let out = ctx.run_ui(raw, |ui| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| {
                        inputs = view.show(ui, player, None);
                    });
            });
            out.drop_without_applying_deltas();
            for input in &inputs {
                player.handle(input);
            }
            inputs
        };

    step_view(vec![], &mut player);
    let start_pos = t.to_screen_pos(Pos2::new(140.0, 130.0));
    let self_overlap = t.to_screen_pos(Pos2::new(150.0, 130.0));
    let over_self_inputs = step_view(
        vec![
            Event::PointerMoved(start_pos),
            Event::PointerButton {
                pos: start_pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            Event::PointerMoved(self_overlap),
        ],
        &mut player,
    );
    assert!(
        !over_self_inputs.iter().any(|i| matches!(
            i,
            coursecraft_logic::Input::DragOver {
                target: Some(t),
                ..
            } if t == "dragObj"
        )),
        "must not emit DragOver for self: {over_self_inputs:?}"
    );
    assert_ne!(player.object_state("dragObj"), Some("drag_over"));

    // Release over self: does not drop onto self.
    step_view(
        vec![Event::PointerButton {
            pos: self_overlap,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
        &mut player,
    );
    assert_eq!(player.dropped_target("dragObj"), None);

    // Drag onto targetA and release: drops onto targetA.
    let target_pos = t.to_screen_pos(Pos2::new(480.0, 160.0));
    step_view(
        vec![
            Event::PointerMoved(self_overlap),
            Event::PointerButton {
                pos: self_overlap,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            Event::PointerMoved(target_pos),
        ],
        &mut player,
    );
    assert_eq!(player.object_state("targetA"), Some("drag_over"));
    step_view(
        vec![Event::PointerButton {
            pos: target_pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
        &mut player,
    );
    assert_eq!(player.dropped_target("dragObj").as_deref(), Some("targetA"));

    // (b) Keyboard pickup cycles straight to targetA and never targets dragObj.
    let mut kb_player = Player::new(&course).expect("player");
    kb_player.handle(&coursecraft_logic::Input::Start);
    let kb_ctx = egui::Context::default();
    crate::install_fonts(&kb_ctx);
    let mut frame = PlayerFrame::new();
    let mut kb_view = SlideView::new();
    let mut kb_time = 0.0_f64;

    let mut step_frame = |events: Vec<Event>, player: &mut Player<'_>| {
        kb_time += 0.1;
        let raw = RawInput {
            screen_rect: Some(screen),
            events,
            time: Some(kb_time),
            ..Default::default()
        };
        let mut inputs = Vec::new();
        let out = kb_ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    let fo = frame.show(ui, player, &mut kb_view, None);
                    inputs = fo.inputs;
                });
        });
        out.drop_without_applying_deltas();
        for input in &inputs {
            player.handle(input);
        }
    };
    let key = |k: Key| Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };

    for _ in 0..8 {
        step_frame(vec![], &mut kb_player);
    }
    step_frame(vec![key(Key::Tab)], &mut kb_player);
    step_frame(vec![key(Key::Space)], &mut kb_player);
    assert_eq!(kb_player.object_state("targetA"), Some("drag_over"));
    assert_ne!(kb_player.object_state("dragObj"), Some("drag_over"));

    // Cycling through all target slots never highlights dragObj.
    for _ in 0..3 {
        step_frame(vec![key(Key::ArrowRight)], &mut kb_player);
        assert_ne!(kb_player.object_state("dragObj"), Some("drag_over"));
    }
}
