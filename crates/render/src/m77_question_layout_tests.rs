//! Placed answer rows and answer text boxes: drawing, hits, focus order, reading.

use coursecraft_course::{Course, Size};
use coursecraft_logic::{Input, Player};
use egui::{Rect, pos2, vec2};

use crate::compose::{DrawItem, Hit, Visual, compose, compose_authoring};
use crate::focus::FocusTarget;
use crate::layout::SlideTransform;

fn course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1, "id": "ql", "title": "Layout",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "s1", "title": "Scene", "slides": [{
            "id": "slide1", "title": "Slide", "duration_ms": 5000,
            "objects": [
                { "id": "t1", "name": "t1",
                  "kind": { "type": "text", "text": "Beta in my style" },
                  "frame": { "x": 700, "y": 400, "w": 400, "h": 60 } }
            ],
            "question": {
                "kind": "multiple_choice",
                "prompt": "Which one?",
                "prompt_frame": { "x": 40, "y": 20, "w": 600, "h": 60 },
                "choices": [
                    { "id": "a", "text": "Alpha", "correct": true,
                      "frame": { "x": 600, "y": 100, "w": 300, "h": 50 } },
                    { "id": "b", "text": "Beta", "object": "t1" },
                    { "id": "c", "text": "Gamma" }
                ]
            }
        }] }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

fn started(course: &Course) -> Player<'_> {
    let mut player = Player::new(course).expect("player");
    player.handle(&Input::Start);
    player
}

fn row<'a>(items: &'a [DrawItem], id: &str) -> &'a DrawItem {
    items
        .iter()
        .find(|i| {
            i.hit == Hit::Choice(id.to_owned()) && matches!(i.visual, Visual::ChoiceRow { .. })
        })
        .expect("row")
}

#[test]
fn rows_and_prompt_are_drawn_where_the_layout_puts_them() {
    let c = course();
    let slide = c.slide("slide1").expect("slide");
    let player = started(&c);
    for (name, items) in [
        ("player", compose(&player)),
        ("authoring", compose_authoring(&c, slide, None)),
    ] {
        assert_eq!(
            row(&items, "a").rect,
            Rect::from_min_size(pos2(600.0, 100.0), vec2(300.0, 50.0)),
            "{name}"
        );
        assert_eq!(
            row(&items, "b").rect,
            Rect::from_min_size(pos2(700.0, 400.0), vec2(400.0, 60.0)),
            "{name}: the object's frame"
        );
        // The third row keeps the slot of its position.
        assert_eq!(
            row(&items, "c").rect,
            Rect::from_min_size(pos2(80.0, 160.0 + 72.0 * 2.0), vec2(900.0, 56.0)),
            "{name}"
        );
        let prompt = items
            .iter()
            .find(|i| matches!(i.visual, Visual::Prompt { .. }))
            .expect("prompt");
        assert_eq!(
            prompt.rect,
            Rect::from_min_size(pos2(40.0, 20.0), vec2(600.0, 60.0)),
            "{name}"
        );
        // A row backed by an object draws no text of its own.
        assert!(matches!(
            &row(&items, "b").visual,
            Visual::ChoiceRow { text, .. } if text.is_empty()
        ));
    }
}

fn click(items: &[DrawItem], at: egui::Pos2) -> Vec<Input> {
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 720.0));
    let t = SlideTransform::fit(screen, Size { w: 1280, h: 720 }).expect("fit");
    let mut pointer = crate::view::PointerState::default();
    let events = vec![
        egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::default(),
        },
        egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        },
    ];
    pointer.handle_events(&events, &t, items, &|_| false)
}

#[test]
fn a_click_on_a_placed_row_or_its_text_box_selects_that_answer() {
    let c = course();
    let player = started(&c);
    let items = compose(&player);
    for (id, at) in [
        ("a", pos2(750.0, 125.0)),
        ("b", pos2(900.0, 430.0)),
        ("c", pos2(300.0, 332.0)),
    ] {
        assert_eq!(
            click(&items, at),
            vec![Input::SelectChoice {
                choice: id.to_owned()
            }],
            "click on {id}"
        );
    }
    // The old automatic place of a moved row is empty now.
    assert!(click(&items, pos2(200.0, 190.0)).is_empty());
    // The text box item itself picks the answer.
    assert!(
        items
            .iter()
            .any(|i| matches!(&i.visual, Visual::Text { .. })
                && i.hit == Hit::Choice("b".to_owned()))
    );
}

#[test]
fn focus_follows_the_choice_order_and_skips_the_text_box() {
    let c = course();
    let player = started(&c);
    let list = crate::focus::build_list(&player, false, false, false);
    let stops: Vec<&FocusTarget> = list
        .iter()
        .filter(|t| matches!(t, FocusTarget::Choice(_) | FocusTarget::Object(_)))
        .collect();
    assert_eq!(
        stops,
        vec![
            &FocusTarget::Choice("a".into()),
            &FocusTarget::Choice("b".into()),
            &FocusTarget::Choice("c".into()),
        ]
    );
}

#[test]
fn the_answer_is_read_with_the_text_boxs_text_and_the_box_is_not_read_twice() {
    let c = course();
    let player = started(&c);
    let mut frame = crate::player_frame::PlayerFrame::new();
    frame.focus_mut().rebuild(&player, false, false, false);
    let items = compose(&player);
    let tree = crate::access::build_access_tree(&player, &frame, &items, false, false);
    let labels: Vec<&str> = tree.nodes.iter().map(|n| n.label.as_str()).collect();
    assert_eq!(
        labels.iter().filter(|l| **l == "Beta in my style").count(),
        1,
        "{labels:?}"
    );
    let b = tree
        .nodes
        .iter()
        .find(|n| n.key == "choice:slide1:b")
        .expect("choice node");
    assert_eq!(b.label, "Beta in my style");
    let prompt = tree
        .nodes
        .iter()
        .find(|n| n.key == "prompt:slide1")
        .expect("prompt node");
    assert_eq!(prompt.rect.min, pos2(40.0, 20.0));
}
