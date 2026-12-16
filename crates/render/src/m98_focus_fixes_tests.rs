//! M98 focus and render fixes (L16, L11).

use coursecraft_course::Course;
use coursecraft_logic::{Input, Player};
use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};
use serde_json::{Value, json};

use crate::focus::{ExternalFocus, FocusManager, FocusTarget};
use crate::view::SlideView;

fn course(slides: Value) -> Course {
    let raw = json!({
        "schema_version": 1,
        "id": "m98-focus-fixes",
        "title": "M98 Focus Fixes",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "sc", "title": "Scene", "slides": slides }]
    });
    Course::from_json(&raw.to_string()).expect("valid course")
}

fn started(course: &Course) -> Player<'_> {
    let mut player = Player::new(course).expect("player");
    player.handle(&Input::Start);
    player
}

fn button(id: &str, x: f64, y: f64) -> Value {
    json!({
        "id": id,
        "kind": { "type": "button", "label": id },
        "frame": { "x": x, "y": y, "w": 100.0, "h": 40.0 }
    })
}

fn focus_rebuild(ctx: &egui::Context, focus: &mut FocusManager, player: &Player<'_>) {
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 450.0))),
        ..Default::default()
    };
    ctx.begin_pass(raw);
    focus.rebuild(player, false, false, false);
    ctx.end_pass().drop_without_applying_deltas();
}

fn focus_object(ctx: &egui::Context, focus: &mut FocusManager, player: &Player<'_>, id: &str) {
    focus.external(ExternalFocus::Focused(FocusTarget::Object(id.into())));
    let mut drawer = false;
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 450.0))),
        ..Default::default()
    };
    let full = ctx.run_ui(raw, |ui| {
        let _ = focus.update(ui, player, false, false, &mut drawer, None);
    });
    full.drop_without_applying_deltas();
}

fn l16_course() -> Course {
    course(json!([
        {
            "id": "s1",
            "title": "Base",
            "objects": [
                button("first", 20.0, 20.0),
                button("open_lb", 20.0, 80.0),
                button("open_dlg", 20.0, 140.0)
            ],
            "layers": [
                {
                    "id": "dlg",
                    "name": "Dialog",
                    "presentation": "dialog",
                    "objects": [
                        button("dlg_first", 200.0, 20.0),
                        button("dlg_open_lb", 200.0, 80.0),
                        button("dlg_close", 200.0, 140.0)
                    ]
                }
            ],
            "triggers": [
                {
                    "when": { "event": "click", "object": "open_lb" },
                    "action": { "action": "lightbox_slide", "slide": "lb" }
                },
                {
                    "when": { "event": "click", "object": "open_dlg" },
                    "action": { "action": "show_layer", "layer": "dlg" }
                },
                {
                    "when": { "event": "click", "object": "dlg_open_lb" },
                    "action": { "action": "lightbox_slide", "slide": "lb" }
                },
                {
                    "when": { "event": "click", "object": "dlg_close" },
                    "action": { "action": "hide_layer", "layer": "dlg" }
                }
            ]
        },
        {
            "id": "lb",
            "title": "Lightbox",
            "objects": [
                button("go", 40.0, 40.0),
                button("restart", 40.0, 100.0)
            ],
            "triggers": [
                {
                    "when": { "event": "click", "object": "go" },
                    "action": { "action": "jump_to_slide", "target": { "id": "s1" } }
                },
                {
                    "when": { "event": "click", "object": "restart" },
                    "action": { "action": "restart_course" }
                }
            ]
        }
    ]))
}

#[test]
fn m98_l16_jump_from_lightbox_to_base_slide_resets_focus_to_first_item() {
    let c = l16_course();
    let ctx = egui::Context::default();

    // 1. Plain CloseLightbox restores focus to `open_lb`.
    let mut player = started(&c);
    let mut focus = FocusManager::default();
    focus_rebuild(&ctx, &mut focus, &player);
    assert_eq!(focus.focused(), Some(&FocusTarget::Object("first".into())));
    focus_object(&ctx, &mut focus, &player, "open_lb");
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("open_lb".into()))
    );

    player.handle(&Input::Click {
        object: "open_lb".into(),
    });
    assert!(player.lightbox_open());
    focus_rebuild(&ctx, &mut focus, &player);
    assert_eq!(focus.focused(), Some(&FocusTarget::Object("go".into())));

    player.handle(&Input::CloseLightbox);
    assert!(!player.lightbox_open());
    focus_rebuild(&ctx, &mut focus, &player);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("open_lb".into()))
    );

    // 2. Jump from lightbox to its base slide `s1` resets focus to `first`.
    player.handle(&Input::Click {
        object: "open_lb".into(),
    });
    assert!(player.lightbox_open());
    focus_rebuild(&ctx, &mut focus, &player);
    assert_eq!(focus.focused(), Some(&FocusTarget::Object("go".into())));

    player.handle(&Input::Click {
        object: "go".into(),
    });
    assert!(!player.lightbox_open());
    assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s1"));
    focus_rebuild(&ctx, &mut focus, &player);
    assert_eq!(focus.focused(), Some(&FocusTarget::Object("first".into())));
}

#[test]
fn m98_l16_lightbox_from_dialog_close_restores_dialog_focus_and_jump_resets() {
    let c = l16_course();
    let ctx = egui::Context::default();
    let mut player = started(&c);
    let mut focus = FocusManager::default();
    focus_rebuild(&ctx, &mut focus, &player);

    // Open dialog from `open_dlg`, focus `dlg_open_lb`, open lightbox `lb`.
    focus_object(&ctx, &mut focus, &player, "open_dlg");
    player.handle(&Input::Click {
        object: "open_dlg".into(),
    });
    assert_eq!(player.active_dialog_layer_id(), Some("dlg"));
    focus_rebuild(&ctx, &mut focus, &player);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("dlg_first".into()))
    );

    focus_object(&ctx, &mut focus, &player, "dlg_open_lb");
    player.handle(&Input::Click {
        object: "dlg_open_lb".into(),
    });
    assert!(player.lightbox_open());
    focus_rebuild(&ctx, &mut focus, &player);
    assert_eq!(focus.focused(), Some(&FocusTarget::Object("go".into())));

    // Plain CloseLightbox restores focus inside the dialog and preserves dialog return.
    player.handle(&Input::CloseLightbox);
    assert!(!player.lightbox_open());
    assert_eq!(player.active_dialog_layer_id(), Some("dlg"));
    focus_rebuild(&ctx, &mut focus, &player);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("dlg_open_lb".into()))
    );

    // Closing the dialog returns focus to `open_dlg`.
    player.handle(&Input::Click {
        object: "dlg_close".into(),
    });
    assert_eq!(player.active_dialog_layer_id(), None);
    focus_rebuild(&ctx, &mut focus, &player);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("open_dlg".into()))
    );

    // Re-open dialog -> open lightbox -> jump to `s1`: clears dialog returns and resets focus to `first`.
    player.handle(&Input::Click {
        object: "open_dlg".into(),
    });
    focus_rebuild(&ctx, &mut focus, &player);
    focus_object(&ctx, &mut focus, &player, "dlg_open_lb");
    player.handle(&Input::Click {
        object: "dlg_open_lb".into(),
    });
    focus_rebuild(&ctx, &mut focus, &player);
    player.handle(&Input::Click {
        object: "go".into(),
    });
    assert!(!player.lightbox_open());
    assert_eq!(player.active_dialog_layer_id(), None);
    focus_rebuild(&ctx, &mut focus, &player);
    assert_eq!(focus.focused(), Some(&FocusTarget::Object("first".into())));
}

#[test]
fn m98_l16_restart_course_from_lightbox_resets_focus_to_first_item() {
    let c = l16_course();
    let ctx = egui::Context::default();
    let mut player = started(&c);
    let mut focus = FocusManager::default();
    focus_rebuild(&ctx, &mut focus, &player);

    focus_object(&ctx, &mut focus, &player, "open_lb");
    player.handle(&Input::Click {
        object: "open_lb".into(),
    });
    assert!(player.lightbox_open());
    focus_rebuild(&ctx, &mut focus, &player);
    assert_eq!(focus.focused(), Some(&FocusTarget::Object("go".into())));

    // Restarting from inside a lightbox opened on start slide `s1` must bump
    // `slide_entry_seq` so focus resets to `first` rather than restoring `open_lb`.
    player.handle(&Input::Click {
        object: "restart".into(),
    });
    assert!(!player.lightbox_open());
    assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s1"));
    focus_rebuild(&ctx, &mut focus, &player);
    assert_eq!(focus.focused(), Some(&FocusTarget::Object("first".into())));
}

#[test]
fn m98_l11_slide_view_clamps_state_scaled_draggable_inside_slide() {
    let c = course(json!([{
        "id": "s1",
        "title": "Slide 1",
        "objects": [{
            "id": "item1",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
            "frame": { "x": 100.0, "y": 100.0, "w": 60.0, "h": 40.0 },
            "initial_state": "selected",
            "states": [{ "name": "selected", "scale": 2.0 }],
            "drag": { "targets": [], "snap": false, "return_on_miss": false }
        }]
    }]));
    let mut player = started(&c);
    let ctx = egui::Context::default();
    let mut view = SlideView::new();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));

    let run_frame = |view: &mut SlideView, player: &Player<'_>, events: Vec<Event>| {
        let mut inputs = Vec::new();
        let full = ctx.run_ui(
            RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| {
                inputs = view.show(ui, player, None);
            },
        );
        full.drop_without_applying_deltas();
        inputs
    };

    // Initial frame to populate SlideView pointer state.
    let _ = run_frame(&mut view, &player, vec![]);

    // Press centre of item1 (130, 120), drag far past bottom-right corner, release.
    let _ = run_frame(
        &mut view,
        &player,
        vec![Event::PointerButton {
            pos: pos2(130.0, 120.0),
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }],
    );
    let _ = run_frame(
        &mut view,
        &player,
        vec![Event::PointerMoved(pos2(1275.0, 715.0))],
    );
    let inputs = run_frame(
        &mut view,
        &player,
        vec![Event::PointerButton {
            pos: pos2(1275.0, 715.0),
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
    );
    let dropped = inputs.iter().find_map(|input| match input {
        Input::ObjectDropped { object, x, y } if object == "item1" => Some((*x, *y)),
        _ => None,
    });
    let (drop_x, drop_y) = dropped.expect("SlideView should emit ObjectDropped for item1");
    assert!(
        (drop_x - 1190.0).abs() < 0.01,
        "SlideView should clamp scaled drop x to 1190.0, got {drop_x}"
    );
    assert!(
        (drop_y - 660.0).abs() < 0.01,
        "SlideView should clamp scaled drop y to 660.0, got {drop_y}"
    );

    for input in &inputs {
        player.handle(input);
    }
    let vis = player.object_scaled_bounds("item1").expect("scaled bounds");
    assert!(
        (vis.x + vis.w - 1280.0).abs() < 0.01,
        "expected right clamped to 1280.0, got {}",
        vis.x + vis.w
    );
    assert!(
        (vis.y + vis.h - 720.0).abs() < 0.01,
        "expected bottom clamped to 720.0, got {}",
        vis.y + vis.h
    );
}
