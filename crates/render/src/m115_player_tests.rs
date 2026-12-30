//! What the learner typed, dropped and opened: saving text before the next act, the order of
//! dropped objects, the focus of a layer that shows its button late, and drawing details.

use coursecraft_course::{Course, Value as Var};
use coursecraft_logic::{Input, Player};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};
use serde_json::{Value, json};

use crate::compose::{Hit, compose};
use crate::drawer::DrawerTab;
use crate::focus::{ExternalFocus, FocusManager, FocusTarget};
use crate::player_frame::{PlayerFrame, tab_rows};
use crate::view::SlideView;

fn course(slides: Value, variables: Value) -> Course {
    let raw = json!({
        "schema_version": 1,
        "id": "m115-player",
        "title": "Player",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": variables,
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
        "frame": { "x": x, "y": y, "w": 160.0, "h": 60.0 }
    })
}

fn typing_course() -> Course {
    course(
        json!([
            {
                "id": "s1",
                "title": "One",
                "duration_ms": 10000,
                "objects": [
                    {
                        "id": "field",
                        "kind": { "type": "text_entry", "variable": "Name", "placeholder": "Name" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 400.0, "h": 60.0 }
                    },
                    button("jump", 100.0, 300.0)
                ],
                "triggers": [{
                    "when": { "event": "click", "object": "jump" },
                    "action": { "action": "jump_to_slide", "target": "next" }
                }]
            },
            { "id": "s2", "title": "Two", "duration_ms": 10000 }
        ]),
        json!([{ "name": "Name", "value": "" }]),
    )
}

/// One frame of the player. What it sends goes to the runtime, as a host does.
fn frame(
    ctx: &egui::Context,
    chrome: &mut PlayerFrame,
    view: &mut SlideView,
    player: &mut Player<'_>,
    time: f64,
    events: Vec<Event>,
) -> Vec<Input> {
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
        time: Some(time),
        events,
        ..Default::default()
    };
    let mut inputs = Vec::new();
    ctx.run_ui(raw, |ui| {
        inputs = chrome.show(ui, player, view, None).inputs;
    })
    .drop_without_applying_deltas();
    for input in &inputs {
        player.handle(input);
    }
    inputs
}

fn press(pos: Pos2, pressed: bool) -> Vec<Event> {
    vec![
        Event::PointerMoved(pos),
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::default(),
        },
    ]
}

#[test]
fn text_is_saved_before_a_click_that_leaves_the_slide() {
    // The second press is longer than the one the interface library calls a click.
    for held in [0.05, 2.0] {
        let course = typing_course();
        let mut player = started(&course);
        let ctx = egui::Context::default();
        let mut chrome = PlayerFrame::new();
        let mut view = SlideView::new();
        let mut time = 0.0;
        let mut run = |player: &mut Player<'_>, view: &mut SlideView, wait: f64, events| {
            time += wait;
            frame(&ctx, &mut chrome, view, player, time, events)
        };
        run(&mut player, &mut view, 0.1, Vec::new());
        let at = |view: &SlideView, x: f32, y: f32| {
            view.last_transform()
                .expect("a slide on screen")
                .to_screen_pos(pos2(x, y))
        };
        let field = at(&view, 200.0, 130.0);
        run(&mut player, &mut view, 0.1, press(field, true));
        run(&mut player, &mut view, 0.05, press(field, false));
        run(&mut player, &mut view, 0.1, vec![Event::Text("Bob".into())]);
        let jump = at(&view, 180.0, 330.0);
        run(&mut player, &mut view, 0.5, press(jump, true));
        run(&mut player, &mut view, held, press(jump, false));
        assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s2"));
        assert_eq!(player.variable("Name"), Some(&Var::Text("Bob".into())));
    }
}

#[test]
fn an_object_dropped_on_its_target_is_drawn_just_above_it() {
    let shape = |id: &str, x: f64| {
        json!({
            "id": id,
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
            "frame": { "x": x, "y": 100.0, "w": 300.0, "h": 300.0 }
        })
    };
    let mut piece = button("piece", 50.0, 500.0);
    piece["drag"] = json!({ "targets": ["target"] });
    let course = course(
        json!([{
            "id": "s1",
            "title": "One",
            "duration_ms": 10000,
            "objects": [piece, shape("target", 600.0), shape("over", 850.0)]
        }]),
        json!([]),
    );
    let mut player = started(&course);
    let order = |player: &Player<'_>| {
        let mut ids: Vec<String> = compose(player)
            .into_iter()
            .filter_map(|item| match item.hit {
                Hit::Object(id) => Some(id),
                _ => None,
            })
            .collect();
        ids.dedup();
        ids
    };
    assert_eq!(order(&player), ["piece", "target", "over"]);
    player.handle(&Input::ObjectDropped {
        object: "piece".into(),
        x: 660.0,
        y: 220.0,
    });
    assert_eq!(order(&player), ["target", "piece", "over"]);
}

#[test]
fn a_layer_whose_button_appears_late_gets_the_focus_then() {
    let mut late = button("late", 400.0, 300.0);
    late["timing"] = json!({ "start_ms": 700 });
    let course = course(
        json!([{
            "id": "s1",
            "title": "One",
            "duration_ms": 10000,
            "objects": [button("open", 20.0, 20.0), button("other", 20.0, 120.0)],
            "layers": [{
                "id": "info",
                "name": "Info",
                "duration_ms": 5000,
                "hide_base_objects": true,
                "objects": [late]
            }],
            "triggers": [{
                "when": { "event": "click", "object": "open" },
                "action": { "action": "show_layer", "layer": "info" }
            }]
        }]),
        json!([]),
    );
    let ctx = egui::Context::default();
    let update = |focus: &mut FocusManager, player: &Player<'_>, events: Vec<Event>| {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 450.0))),
            events,
            ..Default::default()
        };
        let mut drawer = false;
        ctx.run_ui(raw, |ui| {
            focus.update(ui, player, true, true, &mut drawer, None);
        })
        .drop_without_applying_deltas();
    };
    for moved in [false, true] {
        let mut player = started(&course);
        let mut focus = FocusManager::new();
        focus.external(ExternalFocus::Focused(FocusTarget::Object("open".into())));
        update(&mut focus, &player, Vec::new());
        update(&mut focus, &player, Vec::new());
        player.handle(&Input::Click {
            object: "open".into(),
        });
        update(&mut focus, &player, Vec::new());
        update(&mut focus, &player, Vec::new());
        if moved {
            let tab = Event::Key {
                key: Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::default(),
            };
            update(&mut focus, &player, vec![tab]);
        }
        let before = focus.focused().cloned();
        player.handle(&Input::Tick { ms: 800 });
        update(&mut focus, &player, Vec::new());
        let late = FocusTarget::Object("late".into());
        if moved {
            assert_eq!(focus.focused().cloned(), before);
            assert_ne!(focus.focused(), Some(&late));
        } else {
            assert_eq!(focus.focused(), Some(&late));
        }
    }
}

#[test]
fn drawer_tabs_that_do_not_fit_go_on_another_row() {
    let named = |width: f32| {
        [
            (DrawerTab::Menu, 40.0),
            (DrawerTab::Resources, width),
            (DrawerTab::Glossary, width),
        ]
    };
    assert_eq!(tab_rows(&named(60.0), 240.0, 4.0).len(), 1);
    let rows = tab_rows(&named(100.0), 240.0, 4.0);
    assert_eq!(rows.len(), 2);
    for row in &rows {
        let total: f32 = row.iter().map(|(_, w)| w + 4.0).sum();
        assert!((total - 244.0).abs() < 0.1, "every row is filled");
    }
}
