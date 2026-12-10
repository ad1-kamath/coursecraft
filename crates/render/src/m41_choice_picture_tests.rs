//! Answer pictures (M41 task 12): drawing, hits and reading.

use coursecraft_course::{Course, Size};
use coursecraft_logic::{Input, Player};
use egui::{Rect, pos2, vec2};

use crate::compose::{DrawItem, Hit, Visual, compose, compose_authoring};
use crate::layout::SlideTransform;

fn course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1, "id": "cp", "title": "Pictures",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "s1", "title": "Scene", "slides": [{
            "id": "slide1", "title": "Slide", "duration_ms": 5000,
            "objects": [
                { "id": "t1", "name": "t1",
                  "kind": { "type": "text", "text": "Drawn by a text box" },
                  "frame": { "x": 700, "y": 400, "w": 400, "h": 60 } }
            ],
            "question": {
                "kind": "multiple_choice",
                "prompt": "Which one?",
                "choices": [
                    { "id": "a", "text": "Alpha", "correct": true,
                      "picture": { "src": "alpha.png", "alt": "A red apple" } },
                    { "id": "b", "text": "",
                      "picture": { "src": "beta.png", "alt": "A green pear" } },
                    { "id": "c", "text": "Gamma", "object": "t1",
                      "picture": { "src": "gamma.png", "alt": "Never drawn" } },
                    { "id": "d", "text": "Delta" }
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

fn picture<'a>(items: &'a [DrawItem], src: &str) -> Option<&'a DrawItem> {
    items
        .iter()
        .find(|i| matches!(&i.visual, Visual::Image { src: s, .. } if s == src))
}

#[test]
fn the_picture_is_drawn_inside_its_row_and_the_text_makes_room() {
    let c = course();
    let slide = c.slide("slide1").expect("slide");
    let player = started(&c);
    for (name, items) in [
        ("player", compose(&player)),
        ("authoring", compose_authoring(&c, slide, None)),
    ] {
        // Beside text: at the row's right end, text kept clear of it.
        let a_row = row(&items, "a");
        let a_pic = picture(&items, "alpha.png").unwrap_or_else(|| panic!("{name}: picture a"));
        assert!(a_row.rect.contains_rect(a_pic.rect), "{name}");
        assert!(a_pic.rect.min.x > a_row.rect.center().x, "{name}");
        assert_eq!(
            a_pic.hit,
            Hit::None,
            "{name}: a click falls through to the row"
        );
        match &a_row.visual {
            Visual::ChoiceRow { picture_inset, .. } => {
                assert!(
                    (a_row.rect.max.x - picture_inset - a_pic.rect.min.x).abs() < 0.01,
                    "{name}: text stops at the picture"
                );
            }
            other => panic!("{other:?}"),
        }
        // Picture-only: right after the mark, no text inset.
        let b_row = row(&items, "b");
        let b_pic = picture(&items, "beta.png").unwrap_or_else(|| panic!("{name}: picture b"));
        assert!(b_row.rect.contains_rect(b_pic.rect), "{name}");
        assert!(b_pic.rect.min.x < b_row.rect.center().x, "{name}");
        assert!(matches!(
            &b_row.visual,
            Visual::ChoiceRow { picture_inset, text, .. } if *picture_inset == 0.0 && text.is_empty()
        ));
        // Drawn by an object: the picture is not drawn.
        assert!(picture(&items, "gamma.png").is_none(), "{name}");
        // No picture, no extra item and no inset.
        assert!(matches!(
            &row(&items, "d").visual,
            Visual::ChoiceRow { picture_inset, .. } if *picture_inset == 0.0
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
fn a_click_on_the_picture_selects_the_answer() {
    let c = course();
    let player = started(&c);
    let items = compose(&player);
    for (id, src) in [("a", "alpha.png"), ("b", "beta.png")] {
        let at = picture(&items, src).expect("picture").rect.center();
        assert_eq!(
            click(&items, at),
            vec![Input::SelectChoice {
                choice: id.to_owned()
            }],
            "click on the picture of {id}"
        );
    }
}

#[test]
fn the_alt_text_is_read_with_the_answer_and_the_picture_is_not_read_twice() {
    let c = course();
    let player = started(&c);
    let mut frame = crate::player_frame::PlayerFrame::new();
    frame.focus_mut().rebuild(&player, false, false, false);
    let items = compose(&player);
    let tree = crate::access::build_access_tree(&player, &frame, &items, false, false);
    let label = |key: &str| {
        tree.nodes
            .iter()
            .find(|n| n.key == key)
            .unwrap_or_else(|| panic!("node {key}"))
            .label
            .clone()
    };
    assert_eq!(label("choice:slide1:a"), "Alpha, A red apple");
    assert_eq!(label("choice:slide1:b"), "A green pear");
    assert_eq!(label("choice:slide1:c"), "Drawn by a text box");
    assert_eq!(label("choice:slide1:d"), "Delta");
    let alts = tree
        .nodes
        .iter()
        .filter(|n| n.label.contains("apple") || n.label.contains("pear"))
        .count();
    assert_eq!(alts, 2, "one node per answer, none for the pictures");
}

#[test]
fn the_row_stays_keyboard_focusable_with_its_picture() {
    let c = course();
    let player = started(&c);
    let list = crate::focus::build_list(&player, false, false, false);
    let choices = list
        .iter()
        .filter(|t| matches!(t, crate::focus::FocusTarget::Choice(_)))
        .count();
    assert_eq!(choices, 4);
}

fn course_with(question: serde_json::Value) -> Course {
    let json = serde_json::json!({
        "schema_version": 1, "id": "cp2", "title": "Pictures",
        "slide_size": { "w": 1280, "h": 720 },
        "quiz": { "passing_percent": 50 },
        "scenes": [{ "id": "s1", "title": "Scene", "slides": [{
            "id": "slide1", "title": "Slide", "duration_ms": 5000,
            "objects": [
                { "id": "btn-submit", "kind": { "type": "button", "label": "Submit" },
                  "frame": { "x": 1000, "y": 600, "w": 200, "h": 60 } },
                { "id": "btn-review", "kind": { "type": "button", "label": "Review" },
                  "frame": { "x": 1000, "y": 500, "w": 200, "h": 60 } }
            ],
            "question": question,
            "triggers": [
                { "action": { "action": "submit_question" },
                  "when": { "event": "click", "object": "btn-submit" } },
                { "action": { "action": "review_quiz" },
                  "when": { "event": "click", "object": "btn-review" } }
            ]
        }] }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

#[test]
fn a_placed_row_carries_its_picture_and_the_automatic_slot_stays_empty() {
    let c = course_with(serde_json::json!({
        "kind": "multiple_choice",
        "prompt": "Which?",
        "choices": [
            { "id": "a", "text": "Alpha", "correct": true,
              "frame": { "x": 600, "y": 300, "w": 300, "h": 50 },
              "picture": { "src": "alpha.png", "alt": "Apple" } },
            { "id": "b", "text": "Beta" }
        ]
    }));
    let slide = c.slide("slide1").expect("slide");
    let player = started(&c);
    for (name, items) in [
        ("player", compose(&player)),
        ("authoring", compose_authoring(&c, slide, None)),
    ] {
        let a_row = row(&items, "a");
        assert_eq!(
            a_row.rect,
            Rect::from_min_size(pos2(600.0, 300.0), vec2(300.0, 50.0)),
            "{name}"
        );
        let pic = picture(&items, "alpha.png").unwrap_or_else(|| panic!("{name}: picture"));
        assert!(a_row.rect.contains_rect(pic.rect), "{name}: {:?}", pic.rect);
        assert!(pic.rect.width() <= 42.0, "{name}: sized by the placed row");
        // The automatic slot of the first row is empty now: the only item there is row b's.
        let slot = pos2(120.0, 190.0);
        assert!(
            !items
                .iter()
                .any(|i| i.hit == Hit::Choice("a".into()) && i.rect.contains(slot)),
            "{name}"
        );
    }
}

#[test]
fn the_picture_gives_way_to_the_review_mark() {
    let c = course_with(serde_json::json!({
        "kind": "multiple_choice",
        "prompt": "Which?",
        "points": 10,
        "choices": [
            { "id": "a", "text": "Alpha", "correct": true,
              "picture": { "src": "alpha.png", "alt": "Apple" } },
            { "id": "b", "text": "Beta" }
        ]
    }));
    let mut player = started(&c);
    player.handle(&Input::SelectChoice { choice: "a".into() });
    let plain = compose(&player);
    let before = picture(&plain, "alpha.png").expect("picture").rect;
    player.handle(&Input::Click {
        object: "btn-submit".into(),
    });
    player.handle(&Input::Click {
        object: "btn-review".into(),
    });
    assert!(player.is_reviewing());
    let items = compose(&player);
    let a_row = row_any(&items, "alpha-row");
    let pic = picture(&items, "alpha.png").expect("picture in review");
    // The tick sits at the row's right end; the picture is clear of it.
    let radius = a_row.rect.height() * 0.3;
    let mark_left = a_row.rect.max.x - 8.0 - 2.0 * radius;
    assert!(
        pic.rect.max.x <= mark_left,
        "picture {:?} overlaps the mark at {mark_left}",
        pic.rect
    );
    assert!(pic.rect.max.x < before.max.x, "moved left in review");
    assert!(a_row.rect.contains_rect(pic.rect));
}

fn row_any<'a>(items: &'a [DrawItem], _name: &str) -> &'a DrawItem {
    items
        .iter()
        .find(|i| matches!(&i.visual, Visual::ChoiceRow { text, .. } if text == "Alpha"))
        .expect("Alpha row")
}

#[test]
fn the_picture_waits_for_the_question_timing_like_its_row() {
    let c = course_with(serde_json::json!({
        "kind": "multiple_choice",
        "prompt": "Which?",
        "timing": { "start_ms": 2000 },
        "choices": [
            { "id": "a", "text": "Alpha", "correct": true,
              "picture": { "src": "alpha.png", "alt": "Apple" } },
            { "id": "b", "text": "Beta" }
        ]
    }));
    let mut player = started(&c);
    let early = compose(&player);
    assert!(picture(&early, "alpha.png").is_none(), "no picture yet");
    assert!(
        !early
            .iter()
            .any(|i| matches!(i.visual, Visual::ChoiceRow { .. })),
        "and no rows yet"
    );
    player.handle(&Input::Tick { ms: 2500 });
    let later = compose(&player);
    assert!(picture(&later, "alpha.png").is_some());
    assert!(
        later
            .iter()
            .any(|i| matches!(i.visual, Visual::ChoiceRow { .. }))
    );
}

#[test]
fn the_picture_animates_with_the_question_rows() {
    let c = course_with(serde_json::json!({
        "kind": "multiple_choice",
        "prompt": "Which?",
        "entrance": { "effect": { "type": "fade" }, "duration_ms": 1000, "easing": "linear" },
        "choices": [
            { "id": "a", "text": "Alpha", "correct": true,
              "picture": { "src": "alpha.png", "alt": "Apple" } },
            { "id": "b", "text": "Beta" }
        ]
    }));
    let mut player = started(&c);
    player.handle(&Input::Tick { ms: 200 });
    let items = compose(&player);
    let row_anim = row(&items, "a").group_anim.clone();
    let pic_anim = picture(&items, "alpha.png")
        .expect("picture")
        .group_anim
        .clone();
    assert!(row_anim.is_some(), "the entrance is playing");
    assert_eq!(pic_anim, row_anim, "the picture is part of the block");
}

#[test]
fn a_narrow_placed_row_shrinks_its_picture_clear_of_the_mark() {
    let c = course_with(serde_json::json!({
        "kind": "multiple_choice",
        "prompt": "Which?",
        "choices": [
            { "id": "a", "text": "Alpha", "correct": true,
              "frame": { "x": 600, "y": 300, "w": 60, "h": 56 },
              "picture": { "src": "alpha.png", "alt": "Apple" } },
            { "id": "b", "text": "Beta" }
        ]
    }));
    let player = started(&c);
    let items = compose(&player);
    let a_row = row(&items, "a");
    let pic = picture(&items, "alpha.png").expect("shrunk picture");
    assert!(a_row.rect.contains_rect(pic.rect), "{:?}", pic.rect);
    assert!(
        pic.rect.min.x >= a_row.rect.min.x + 44.0 - 0.01,
        "picture {:?} covers the radio at {:?}",
        pic.rect,
        a_row.rect
    );
}

fn reviewed<'a>(items: &'a [DrawItem], id: &str) -> &'a DrawItem {
    items
        .iter()
        .find(|i| {
            i.hit == Hit::QuestionChrome(id.to_owned())
                && matches!(i.visual, Visual::ChoiceRow { .. })
        })
        .expect("review row")
}

#[test]
fn narrow_placed_rows_in_review_omit_or_shrink_the_picture_away_from_the_mark() {
    // Beside text, w=80 in review: no room between the radio and the review
    // mark, so the picture is omitted instead of overflowing the row.
    let c = course_with(serde_json::json!({
        "kind": "multiple_choice",
        "prompt": "Which?",
        "choices": [
            { "id": "a", "text": "Alpha", "correct": true,
              "frame": { "x": 600, "y": 300, "w": 80, "h": 56 },
              "picture": { "src": "alpha.png", "alt": "Apple" } },
            { "id": "b", "text": "Beta" }
        ]
    }));
    let mut player = started(&c);
    player.handle(&Input::SelectChoice { choice: "a".into() });
    player.handle(&Input::Click {
        object: "btn-submit".into(),
    });
    player.handle(&Input::Click {
        object: "btn-review".into(),
    });
    assert!(player.is_reviewing());
    let items = compose(&player);
    let a_row = reviewed(&items, "a");
    assert!(
        picture(&items, "alpha.png").is_none(),
        "no room in review: {:?}",
        a_row.rect
    );

    // Picture-only, w=120 in review: the picture shrinks to sit strictly
    // between the radio and the review mark.
    let c = course_with(serde_json::json!({
        "kind": "multiple_choice",
        "prompt": "Which?",
        "choices": [
            { "id": "a", "text": "", "correct": true,
              "frame": { "x": 600, "y": 300, "w": 120, "h": 56 },
              "picture": { "src": "alpha.png", "alt": "Apple" } },
            { "id": "b", "text": "Beta" }
        ]
    }));
    let mut player = started(&c);
    player.handle(&Input::SelectChoice { choice: "a".into() });
    player.handle(&Input::Click {
        object: "btn-submit".into(),
    });
    player.handle(&Input::Click {
        object: "btn-review".into(),
    });
    assert!(player.is_reviewing());
    let items = compose(&player);
    let a_row = reviewed(&items, "a");
    let pic = picture(&items, "alpha.png").expect("shrunk picture in review");
    let reserve = 8.0 + 0.6 * a_row.rect.height() + 4.0;
    assert!(
        pic.rect.min.x >= a_row.rect.min.x + 44.0 - 0.01,
        "picture {:?} covers the radio",
        pic.rect
    );
    assert!(
        pic.rect.max.x <= a_row.rect.max.x - reserve - 4.0 + 0.01,
        "picture {:?} overlaps the review mark",
        pic.rect
    );
}
