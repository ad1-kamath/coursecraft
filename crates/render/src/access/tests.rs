use std::collections::BTreeSet;

use coursecraft_course::Course;
use coursecraft_logic::{Input, Player};
use serde_json::{Value, json};

use super::{
    AccessNode, AccessRole, AccessTree, DomKeyAction, announcement, build_access_tree,
    dom_element_id, dom_key_action, dom_parent_key, is_container_role,
};
use crate::PlayerFrame;
use crate::compose::compose;
use crate::focus::{ChromeButton, FocusTarget};

const SHOWCASE_JSON: &str = include_str!("../../../../examples/showcase/course.json");

fn course(slides: Value) -> Course {
    let text = json!({
        "schema_version": 1,
        "id": "access-test",
        "title": "Access Test",
        "scenes": [{ "id": "sc", "title": "Scene", "slides": slides }]
    })
    .to_string();
    Course::from_json(&text).expect("valid course")
}

fn player(course: &Course) -> Player<'_> {
    let mut player = Player::new(course).expect("valid player");
    player.handle(&Input::Start);
    player
}

fn tree_for(player: &Player<'_>, show_nav: bool, show_menu: bool) -> AccessTree {
    let mut frame = PlayerFrame::new();
    let drawer = frame.drawer_open();
    frame
        .focus_mut()
        .rebuild(player, show_nav, show_menu, drawer);
    let items = compose(player);
    build_access_tree(player, &frame, &items, show_nav, show_menu)
}

fn text_object(id: &str, text: &str) -> Value {
    json!({
        "id": id,
        "kind": { "type": "text", "text": text },
        "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 40.0 }
    })
}

fn button_object(id: &str, label: &str) -> Value {
    json!({
        "id": id,
        "kind": { "type": "button", "label": label },
        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 40.0 }
    })
}

fn table_object(id: &str) -> Value {
    json!({
        "id": id,
        "name": "Scores",
        "kind": {
            "type": "table",
            "columns": [0.5, 0.5],
            "rows": [
                {
                    "height": 0.4,
                    "cells": [
                        { "text": "Name" },
                        { "text": "Score" }
                    ]
                },
                {
                    "height": 0.6,
                    "cells": [
                        { "text": "Ada" },
                        { "text": "10" }
                    ]
                }
            ],
            "header_row": true
        },
        "frame": { "x": 0.0, "y": 0.0, "w": 400.0, "h": 200.0 }
    })
}

fn shape_object(id: &str, text: &str) -> Value {
    json!({
        "id": id,
        "kind": {
            "type": "shape",
            "shape": "rectangle",
            "fill": "#D0D7DE",
            "text": { "text": text }
        },
        "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 80.0 }
    })
}

fn targets(tree: &AccessTree) -> Vec<FocusTarget> {
    tree.nodes
        .iter()
        .filter_map(|node| node.target.clone())
        .collect()
}

fn find(tree: &AccessTree, predicate: impl Fn(&AccessNode) -> bool) -> Option<&AccessNode> {
    tree.nodes.iter().find(|node| predicate(node))
}

#[test]
fn every_showcase_slide_interactive_order_matches_the_focus_manager() {
    let course = Course::from_json(SHOWCASE_JSON).expect("valid showcase");
    let boxed: &'static Course = Box::leak(Box::new(course.clone()));
    let mut player = Player::new(boxed).expect("valid player");
    player.handle(&Input::Start);
    let slide_ids: Vec<String> = boxed.slides().map(|s| s.id.clone()).collect();
    assert!(!slide_ids.is_empty());

    for slide_id in slide_ids {
        player.handle(&Input::GoTo {
            slide: slide_id.clone(),
        });
        let mut frame = PlayerFrame::new();
        let drawer = frame.drawer_open();
        frame.focus_mut().rebuild(&player, true, true, drawer);
        let items = compose(&player);
        let tree = build_access_tree(&player, &frame, &items, true, true);

        assert_eq!(
            targets(&tree),
            frame.focus().list().to_vec(),
            "interactive order on slide {slide_id}"
        );
        assert_eq!(
            tree.nodes.first().map(|n| n.role),
            Some(AccessRole::Heading),
            "slide {slide_id} starts with its title"
        );
        let mut keys = BTreeSet::new();
        for node in &tree.nodes {
            assert!(keys.insert(node.key.clone()), "duplicate key {}", node.key);
        }
    }
}

#[test]
fn text_links_are_announced_as_links_after_their_object() {
    let course = course(json!([{
        "id": "s1",
        "title": "Links",
        "objects": [{
            "id": "link-text",
            "kind": {
                "type": "text",
                "text": "Read more",
                "runs": [{
                    "text": "Read more",
                    "link": { "type": "url", "url": "https://example.com" }
                }]
            },
            "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 40.0 }
        }]
    }]));
    let player = player(&course);
    let tree = tree_for(&player, false, false);
    let link_index = tree
        .nodes
        .iter()
        .position(|node| node.role == AccessRole::Link)
        .expect("link node");
    assert!(
        tree.nodes[..link_index]
            .iter()
            .any(|node| node.role == AccessRole::Text),
        "the link is read after its text"
    );
    let node = &tree.nodes[link_index];
    assert_eq!(node.label, "https://example.com");
    assert!(matches!(
        node.target,
        Some(FocusTarget::Link {
            ref object,
            link: coursecraft_course::Link::Url { .. },
            ..
        }) if object == "link-text"
    ));
}

#[test]
fn transport_controls_have_roles_labels_and_values() {
    let course = Course::from_json(SHOWCASE_JSON).expect("valid showcase");
    let player = player(&course);
    let tree = tree_for(&player, true, true);
    let chrome = |button: crate::focus::ChromeButton| {
        tree.nodes
            .iter()
            .find(|node| node.target == Some(FocusTarget::Chrome(button.clone())))
    };

    let play = chrome(crate::focus::ChromeButton::PlayPause).expect("play/pause node");
    assert_eq!(play.role, AccessRole::Button);
    assert_eq!(play.label, "Pause");

    let seek = chrome(crate::focus::ChromeButton::Seek).expect("seek node");
    assert_eq!(seek.role, AccessRole::Slider);
    assert_eq!(seek.label, "Slide position");
    assert!(seek.value.as_deref().is_some_and(|v| v.contains(" / ")));

    let mute = chrome(crate::focus::ChromeButton::Mute).expect("mute node");
    assert_eq!(mute.label, "Mute");

    let volume = chrome(crate::focus::ChromeButton::Volume).expect("volume node");
    assert_eq!(volume.role, AccessRole::Slider);
    assert_eq!(volume.label, "Volume");
    assert!(volume.value.as_deref().is_some_and(|v| v.ends_with('%')));
}

#[test]
fn play_pause_access_label_is_play_at_end_of_slide() {
    let course = Course::from_json(SHOWCASE_JSON).expect("valid showcase");
    let mut player = player(&course);
    let duration = player.seek_info().duration_ms;
    player.handle(&Input::Tick { ms: duration });
    let tree = tree_for(&player, true, true);
    let play = tree
        .nodes
        .iter()
        .find(|node| {
            node.target == Some(FocusTarget::Chrome(crate::focus::ChromeButton::PlayPause))
        })
        .expect("play/pause node");
    assert_eq!(play.label, "Play");
}

#[test]
fn decorative_hidden_and_variable_text_are_handled() {
    let mut decorative = text_object("deco", "Not read");
    decorative["decorative"] = json!(true);
    let mut hidden = text_object("hidden", "Hidden text");
    hidden["initial_state"] = json!("hidden");
    let course = course(json!([{
        "id": "s1",
        "title": "Reading",
        "objects": [
            decorative,
            hidden,
            text_object("live", "Hello %name%"),
            text_object("hostile", "<script>alert(1)</script>")
        ]
    }]));
    let player = player(&course);
    let tree = tree_for(&player, false, false);
    let labels: Vec<&str> = tree.nodes.iter().map(|n| n.label.as_str()).collect();
    assert!(
        labels.contains(&"Hello %name%"),
        "unresolved variable kept plain"
    );
    assert!(
        labels.contains(&"<script>alert(1)</script>"),
        "hostile text is not markup"
    );
    assert!(
        !labels.contains(&"Not read"),
        "decorative object is left out"
    );
    assert!(
        !labels.contains(&"Hidden text"),
        "hidden object is left out"
    );
}

#[test]
fn variable_text_is_resolved() {
    let text = json!({
        "schema_version": 1,
        "id": "access-var",
        "title": "Variables",
        "variables": [{ "name": "name", "value": "Ada" }],
        "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
            "id": "s1",
            "title": "Reading",
            "objects": [text_object("live", "Hello %name%")]
        }]}]
    })
    .to_string();
    let course = Course::from_json(&text).expect("valid course");
    let player = player(&course);
    let tree = tree_for(&player, false, false);
    assert!(
        tree.nodes.iter().any(|n| n.label == "Hello Ada"),
        "variable substituted"
    );
}

#[test]
fn label_fallback_order_is_text_then_description_then_name_then_id() {
    let course = course(json!([{
        "id": "s1",
        "title": "Labels",
        "objects": [
            {
                "id": "btn-text",
                "name": "Name",
                "description": "Description",
                "kind": { "type": "button", "label": "Text" },
                "frame": { "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0 }
            },
            {
                "id": "btn-description",
                "name": "Name",
                "description": "Description",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#ffffff" },
                "frame": { "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0 }
            },
            {
                "id": "btn-name",
                "name": "Name",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#ffffff" },
                "frame": { "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0 }
            },
            {
                "id": "btn-id",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#ffffff" },
                "frame": { "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0 }
            }
        ],
        "triggers": [
            { "action": { "action": "jump_to_slide", "target": "next" }, "when": { "event": "click", "object": "btn-description" } },
            { "action": { "action": "jump_to_slide", "target": "next" }, "when": { "event": "click", "object": "btn-name" } },
            { "action": { "action": "jump_to_slide", "target": "next" }, "when": { "event": "click", "object": "btn-id" } }
        ]
    }]));
    let player = player(&course);
    let tree = tree_for(&player, false, false);
    let label = |id: &str| {
        find(
            &tree,
            |n| matches!(&n.target, Some(FocusTarget::Object(hit)) if hit == id),
        )
        .map(|n| n.label.as_str())
    };
    assert_eq!(label("btn-text"), Some("Text"));
    assert_eq!(label("btn-description"), Some("Description"));
    assert_eq!(label("btn-name"), Some("Name"));
    assert_eq!(label("btn-id"), Some("Shape"));
}

#[test]
fn choice_roles_follow_the_question_kind() {
    let course = course(json!([{
        "id": "s1",
        "title": "Choice",
        "objects": [],
        "question": {
            "kind": "multiple_choice",
            "prompt": "Pick",
            "choices": [
                { "id": "a", "text": "A", "correct": true },
                { "id": "b", "text": "B" }
            ]
        }
    }]));
    let player = player(&course);
    let tree = tree_for(&player, false, false);
    let roles: Vec<AccessRole> = tree
        .nodes
        .iter()
        .filter(|n| matches!(n.target, Some(FocusTarget::Choice(_))))
        .map(|n| n.role)
        .collect();
    assert_eq!(roles, vec![AccessRole::Radio, AccessRole::Radio]);
    assert!(
        tree.nodes
            .iter()
            .any(|n| n.label == "Pick" && n.role == AccessRole::Text)
    );
}

#[test]
fn multiple_response_choices_are_checkboxes() {
    let course = course(json!([{
        "id": "s1",
        "title": "Choice",
        "objects": [],
        "question": {
            "kind": "multiple_response",
            "prompt": "Pick",
            "choices": [
                { "id": "a", "text": "A", "correct": true },
                { "id": "b", "text": "B" }
            ]
        }
    }]));
    let player = player(&course);
    let tree = tree_for(&player, false, false);
    let roles: Vec<AccessRole> = tree
        .nodes
        .iter()
        .filter(|n| matches!(n.target, Some(FocusTarget::Choice(_))))
        .map(|n| n.role)
        .collect();
    assert_eq!(roles, vec![AccessRole::Checkbox, AccessRole::Checkbox]);
}

#[test]
fn true_false_choices_are_radios() {
    let course = course(json!([{
        "id": "s1",
        "title": "Choice",
        "objects": [],
        "question": {
            "kind": "true_false",
            "prompt": "True?",
            "choices": [
                { "id": "true", "text": "True", "correct": true },
                { "id": "false", "text": "False" }
            ]
        }
    }]));
    let player = player(&course);
    let tree = tree_for(&player, false, false);
    assert!(
        tree.nodes
            .iter()
            .filter(|n| matches!(n.target, Some(FocusTarget::Choice(_))))
            .all(|n| n.role == AccessRole::Radio)
    );
}

#[test]
fn essay_fill_in_is_a_text_area_and_short_answer_a_text_box() {
    let essay_course = course(json!([{
        "id": "s1",
        "title": "Essay",
        "objects": [],
        "question": {
            "kind": "essay",
            "prompt": "Tell us more",
            "choices": []
        }
    }]));
    let essay_player = player(&essay_course);
    let tree = tree_for(&essay_player, false, false);
    let node = tree
        .nodes
        .iter()
        .find(|n| n.target == Some(FocusTarget::FillIn))
        .expect("essay node");
    assert_eq!(node.role, AccessRole::TextArea);

    let short_course = course(json!([{
        "id": "s1",
        "title": "Short",
        "objects": [],
        "question": {
            "kind": "short_answer",
            "prompt": "Your name",
            "choices": []
        }
    }]));
    let short_player = player(&short_course);
    let tree = tree_for(&short_player, false, false);
    let node = tree
        .nodes
        .iter()
        .find(|n| n.target == Some(FocusTarget::FillIn))
        .expect("short answer node");
    assert_eq!(node.role, AccessRole::TextBox);
}

#[test]
fn fill_in_is_a_text_box_with_the_prompt_and_value() {
    let course = course(json!([{
        "id": "s1",
        "title": "Fill",
        "objects": [],
        "question": {
            "kind": "fill_in",
            "prompt": "Your name",
            "choices": [],
            "accepted": ["Ada"]
        }
    }]));
    let mut player = player(&course);
    player.handle(&Input::TextEntered {
        text: "Ada".to_owned(),
    });
    let tree = tree_for(&player, false, false);
    let node = find(&tree, |n| n.role == AccessRole::TextBox).expect("text box");
    assert_eq!(node.label, "Your name");
    assert_eq!(node.value.as_deref(), Some("Ada"));
}

#[test]
fn numeric_is_a_text_box_with_the_prompt_and_value() {
    let course = course(json!([{
        "id": "s1",
        "title": "Number",
        "objects": [],
        "question": {
            "kind": "numeric",
            "prompt": "How many?",
            "choices": [],
            "numeric_answers": [{ "condition": "between", "value": 10, "upper": 20 }]
        }
    }]));
    let mut player = player(&course);
    player.handle(&Input::TextEntered {
        text: "15".to_owned(),
    });
    let tree = tree_for(&player, false, false);
    let node = tree
        .nodes
        .iter()
        .find(|n| n.target == Some(FocusTarget::FillIn))
        .expect("numeric text box");
    assert_eq!(node.role, AccessRole::TextBox);
    assert_eq!(node.label, "How many?");
    assert_eq!(node.value.as_deref(), Some("15"));
}

#[test]
fn matching_rows_are_selects_with_options() {
    let course = course(json!([{
        "id": "s1",
        "title": "Match",
        "objects": [],
        "question": {
            "kind": "matching",
            "prompt": "Match",
            "choices": [],
            "pairs": [
                { "id": "a", "left": "Left A", "right": "Right A" },
                { "id": "b", "left": "Left B", "right": "Right B" }
            ]
        }
    }]));
    let mut player = player(&course);
    player.handle(&Input::MatchSelected {
        left: "a".to_owned(),
        right: Some("b".to_owned()),
    });
    let tree = tree_for(&player, false, false);
    let node = find(&tree, |n| n.role == AccessRole::Select).expect("select");
    assert_eq!(node.label, "Left A");
    assert_eq!(node.value.as_deref(), Some("b"));
    assert_eq!(node.options.first().map(|o| o.0.as_str()), Some(""));
    assert!(
        node.options
            .iter()
            .any(|(value, label)| value == "b" && label == "Right B")
    );
}

#[test]
fn hotspot_is_a_slider_with_a_hint_and_marker_count() {
    let course = course(json!([{
        "id": "s1",
        "title": "Hotspot",
        "objects": [{
            "id": "img",
            "kind": { "type": "image", "src": "a.png", "alt": "Floor plan" },
            "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
        }],
        "question": {
            "kind": "hotspot",
            "prompt": "Place it",
            "choices": [],
            "hotspot_image": "img",
            "regions": [{ "id": "r", "shape": "rect", "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0, "correct": true }]
        }
    }]));
    let mut player = player(&course);
    player.handle(&Input::HotspotClicked { x: 5.0, y: 5.0 });
    let tree = tree_for(&player, false, false);
    let node = find(&tree, |n| n.role == AccessRole::Slider).expect("slider");
    assert_eq!(node.label, "Place a marker on the image");
    assert_eq!(node.value.as_deref(), Some("1 placed"));
    assert_eq!(
        node.hint.as_deref(),
        Some("Use the arrow keys, then press Enter.")
    );
}

#[test]
fn sequence_controls_say_direction_and_position() {
    let course = course(json!([{
        "id": "s1",
        "title": "Sequence",
        "objects": [],
        "question": {
            "kind": "sequence",
            "prompt": "Order",
            "choices": [
                { "id": "one", "text": "One" },
                { "id": "two", "text": "Two" },
                { "id": "three", "text": "Three" }
            ]
        }
    }]));
    let player = player(&course);
    let tree = tree_for(&player, false, false);
    let moves: Vec<&str> = tree
        .nodes
        .iter()
        .filter(|n| n.role == AccessRole::Button && n.label.starts_with("Move "))
        .map(|n| n.label.as_str())
        .collect();
    assert!(moves.iter().any(|l| l.ends_with("down, position 1 of 3")));
    assert!(moves.iter().any(|l| l.ends_with("up, position 2 of 3")));
}

#[test]
fn drag_items_are_pressed_buttons_with_a_hint() {
    let course = course(json!([{
        "id": "s1",
        "title": "Drag",
        "objects": [
            {
                "id": "item",
                "kind": { "type": "text", "text": "Apple" },
                "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 40.0 }
            },
            {
                "id": "target",
                "kind": { "type": "text", "text": "Fruit" },
                "frame": { "x": 200.0, "y": 0.0, "w": 100.0, "h": 40.0 }
            }
        ],
        "question": {
            "kind": "drag_drop",
            "prompt": "Drag",
            "choices": [],
            "drag_items": [{ "item": "item", "target": "target" }],
            "drop_targets": ["target"]
        }
    }]));
    let mut player = player(&course);
    player.handle(&Input::DragDropped {
        item: "item".to_owned(),
        target: Some("target".to_owned()),
        x: 200.0,
        y: 0.0,
    });
    let tree = tree_for(&player, false, false);
    let node = find(
        &tree,
        |n| matches!(&n.target, Some(FocusTarget::DragItem(id)) if id == "item"),
    )
    .expect("drag item");
    assert_eq!(node.role, AccessRole::Button);
    assert_eq!(node.pressed, Some(false));
    assert!(node.label.ends_with(", on Fruit"));
    assert!(
        node.hint
            .as_deref()
            .is_some_and(|h| h.contains("Press Space"))
    );
}

#[test]
fn an_image_without_alt_or_description_stays_with_an_empty_label() {
    let course = course(json!([{
        "id": "s1",
        "title": "Image",
        "objects": [{
            "id": "img",
            "kind": { "type": "image", "src": "a.png" },
            "frame": { "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0 }
        }]
    }]));
    let player = player(&course);
    let tree = tree_for(&player, false, false);
    let node = find(&tree, |n| n.role == AccessRole::Image).expect("image");
    assert_eq!(node.label, "");
}

#[test]
fn announcement_for_a_slide_change_names_the_position_and_title() {
    let course = course(json!([
        { "id": "s1", "title": "One", "objects": [text_object("a", "A")] },
        { "id": "s2", "title": "Two", "objects": [text_object("b", "B")] }
    ]));
    let mut player = player(&course);
    let first = tree_for(&player, false, false);
    assert_eq!(
        announcement(None, &first, &player).as_deref(),
        Some("Slide 1 of 2: One")
    );
    player.handle(&Input::Next);
    let second = tree_for(&player, false, false);
    assert_eq!(
        announcement(Some(&first), &second, &player).as_deref(),
        Some("Slide 2 of 2: Two")
    );
}

#[test]
fn announcement_uses_the_drawn_total_and_position() {
    fn question_slide(id: &str) -> Value {
        json!({
            "id": id,
            "title": id,
            "question": {
                "kind": "multiple_choice",
                "prompt": "Pick one",
                "choices": [
                    { "id": "a", "text": "A" },
                    { "id": "b", "text": "B", "correct": true }
                ],
                "attempts": 1
            },
            "triggers": [{
                "action": { "action": "submit_question" },
                "when": { "event": "submit" }
            }]
        })
    }
    let bank_slides: Vec<Value> = (1..=5).map(|i| question_slide(&format!("bq{i}"))).collect();
    let text = json!({
        "schema_version": 1,
        "id": "draw-access",
        "title": "Draw Access",
        "scenes": [{ "id": "sc", "title": "Scene", "slides": [
            { "id": "s-intro", "title": "Intro" },
            { "id": "s-draw", "title": "Draw", "draw": { "bank": "bank1", "count": 2 } },
            { "id": "s-end", "title": "End" }
        ]}],
        "banks": [{ "id": "bank1", "title": "Bank One", "slides": bank_slides }]
    })
    .to_string();
    let course = Course::from_json(&text).expect("valid course");
    let mut player = player(&course);
    // Drawn total is 4 (intro + 2 drawn + end), not the 3 scene slides or 8 total.
    let first = tree_for(&player, false, false);
    assert_eq!(
        announcement(None, &first, &player).as_deref(),
        Some("Slide 1 of 4: Intro")
    );
    player.handle(&Input::Next);
    let drawn_title = player.current_slide().unwrap().title.clone();
    let second = tree_for(&player, false, false);
    assert_eq!(
        announcement(Some(&first), &second, &player).as_deref(),
        Some(format!("Slide 2 of 4: {drawn_title}").as_str())
    );
}

#[test]
fn announcement_reads_a_newly_visible_layer() {
    let course = course(json!([{
        "id": "s1",
        "title": "Layer",
        "objects": [button_object("open", "Open")],
        "layers": [{
            "id": "feedback",
            "name": "Feedback",
            "objects": [text_object("msg", "Well done")]
        }],
        "triggers": [{
            "action": { "action": "show_layer", "layer": "feedback" },
            "when": { "event": "click", "object": "open" }
        }]
    }]));
    let mut player = player(&course);
    let before = tree_for(&player, false, false);
    player.handle(&Input::Click {
        object: "open".to_owned(),
    });
    let after = tree_for(&player, false, false);
    assert_eq!(
        announcement(Some(&before), &after, &player).as_deref(),
        Some("Well done")
    );
}

fn drag_node(label: &str, pressed: Option<bool>) -> AccessNode {
    AccessNode {
        key: "drag:s1:item".to_owned(),
        role: AccessRole::Button,
        label: label.to_owned(),
        value: None,
        options: Vec::new(),
        checked: None,
        pressed,
        expanded: None,
        hint: None,
        parent: None,
        labelled_by: None,
        described_by: None,
        radio_group: None,
        disabled: false,
        current: false,
        target: Some(FocusTarget::DragItem("item".to_owned())),
        rect: egui::Rect::NOTHING,
        screen: false,
        lang: None,
    }
}

fn drag_tree(node: AccessNode) -> AccessTree {
    AccessTree {
        title: "Drag".to_owned(),
        nodes: vec![node],
        question_answer: None,
    }
}

#[test]
fn announcement_for_drag_pick_up_hover_and_drop() {
    let course = course(json!([{
        "id": "s1",
        "title": "Drag",
        "objects": [
            { "id": "item", "kind": { "type": "text", "text": "Apple" }, "frame": { "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0 } },
            { "id": "target", "kind": { "type": "text", "text": "Fruit" }, "frame": { "x": 20.0, "y": 0.0, "w": 10.0, "h": 10.0 } }
        ],
        "question": {
            "kind": "drag_drop",
            "prompt": "Drag",
            "choices": [],
            "drag_items": [{ "item": "item", "target": "target" }],
            "drop_targets": ["target"]
        }
    }]));
    let player = player(&course);
    let idle = drag_tree(drag_node("Apple", Some(false)));
    let picked = drag_tree(drag_node("Apple, on Fruit", Some(true)));
    let moved = drag_tree(drag_node("Apple, on Basket", Some(true)));
    let dropped = drag_tree(drag_node("Apple, on Basket", Some(false)));
    assert_eq!(
        announcement(Some(&idle), &picked, &player).as_deref(),
        Some("Picked up Apple")
    );
    assert_eq!(
        announcement(Some(&picked), &moved, &player).as_deref(),
        Some("Apple over Basket")
    );
    assert_eq!(
        announcement(Some(&moved), &dropped, &player).as_deref(),
        Some("Apple dropped on Basket")
    );
}

#[test]
fn announcement_is_none_when_nothing_changed() {
    let course = course(json!([{
        "id": "s1",
        "title": "Still",
        "objects": [text_object("a", "A")]
    }]));
    let player = player(&course);
    let tree = tree_for(&player, false, false);
    assert_eq!(announcement(Some(&tree), &tree, &player), None);
}

fn tree_with_notice(player: &Player<'_>, notice: Option<&str>) -> (PlayerFrame, AccessTree) {
    let mut frame = PlayerFrame::new();
    frame.notice = notice.map(str::to_owned);
    let showing = frame.showing_notice().is_some();
    frame.focus_mut().set_notice_visible(showing);
    let drawer = frame.drawer_open();
    frame.focus_mut().rebuild(player, false, false, drawer);
    let items = compose(player);
    let tree = build_access_tree(player, &frame, &items, false, false);
    (frame, tree)
}

#[test]
fn the_notice_is_read_first_with_its_dismiss_button() {
    let course = course(json!([{
        "id": "s1",
        "title": "One",
        "objects": [button_object("a", "A")]
    }]));
    let player = player(&course);
    let (_frame, tree) = tree_with_notice(&player, Some("Progress is not saved"));
    let notice = tree.nodes.first().expect("notice node");
    assert_eq!(notice.key, "notice");
    assert_eq!(notice.label, "Progress is not saved");
    assert_eq!(
        targets(&tree).first(),
        Some(&FocusTarget::Chrome(
            crate::focus::ChromeButton::DismissNotice
        )),
        "the dismiss button is first in the focus order"
    );
    assert!(
        find(&tree, |n| matches!(
            &n.target,
            Some(FocusTarget::Chrome(
                crate::focus::ChromeButton::DismissNotice
            ))
        ),)
        .is_some_and(|n| n.label == "Dismiss" && n.role == AccessRole::Button),
        "the close button is labelled for screen readers"
    );

    // Without a notice nothing is added.
    let (_frame, plain) = tree_with_notice(&player, None);
    assert!(!plain.nodes.iter().any(|n| n.key == "notice"));
    assert_eq!(
        targets(&plain).first(),
        Some(&FocusTarget::Object("a".into()))
    );
}

#[test]
fn the_notice_is_announced_once_when_it_appears() {
    let course = course(json!([{
        "id": "s1",
        "title": "One",
        "objects": [text_object("a", "A")]
    }]));
    let player = player(&course);
    let (_frame, before) = tree_with_notice(&player, None);
    let (_frame, after) = tree_with_notice(&player, Some("Progress is not saved"));
    assert_eq!(
        announcement(Some(&before), &after, &player).as_deref(),
        Some("Progress is not saved"),
        "the notice text is announced when the banner appears"
    );
    // It is not announced again on later frames.
    assert_eq!(announcement(Some(&after), &after, &player), None);
}

#[test]
fn a_chrome_override_shows_in_the_notice_banner() {
    let mut course = course(json!([{
        "id": "s1",
        "title": "One",
        "objects": [text_object("a", "A")]
    }]));
    for (key, _) in coursecraft_course::CHROME_STRINGS {
        course.strings.insert((*key).to_owned(), format!("[{key}]"));
    }
    let player = player(&course);
    let (_frame, tree) = tree_with_notice(
        &player,
        Some(player.course().chrome_string("reportingLost")),
    );
    let notice = tree
        .nodes
        .iter()
        .find(|n| n.key == "notice")
        .expect("notice");
    assert_eq!(notice.label, "[reportingLost]");
    assert!(
        find(&tree, |n| matches!(
            &n.target,
            Some(FocusTarget::Chrome(
                crate::focus::ChromeButton::DismissNotice
            ))
        ),)
        .is_some_and(|n| n.label == "[dismissNotice]"),
        "the dismiss button uses the override too"
    );
}

#[test]
fn answer_required_announcement_text_is_stable() {
    assert_eq!(
        super::ANSWER_REQUIRED_ANNOUNCEMENT,
        "Please answer the question"
    );
}

fn chrome_overrides() -> Course {
    let mut course = course(json!([{
        "id": "s1",
        "title": "Intro",
        "objects": [
            text_object("a", "Apple"),
            text_object("b", "Basket"),
            {
                "id": "item",
                "kind": { "type": "text", "text": "Apple" },
                "frame": { "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0 }
            }
        ],
        "question": {
            "kind": "drag_drop",
            "prompt": "Drag",
            "choices": [],
            "drag_items": [{ "item": "item", "target": "b" }],
            "drop_targets": ["b"]
        }
    }]));
    for (key, _) in coursecraft_course::CHROME_STRINGS {
        course.strings.insert((*key).to_owned(), format!("[{key}]"));
    }
    course
}

#[test]
fn chrome_overrides_reach_access_labels_and_hints() {
    let mut plain = chrome_overrides();
    plain.strings.clear();
    let overridden = chrome_overrides();
    let plain_player = player(&plain);
    let player = player(&overridden);
    let plain_tree = tree_for(&plain_player, true, true);
    let tree = tree_for(&player, true, true);
    let node_text = |tree: &AccessTree| -> String {
        tree.nodes
            .iter()
            .flat_map(|node| {
                std::iter::once(node.label.clone())
                    .chain(node.hint.clone())
                    .chain(node.options.iter().map(|(_, label)| label.clone()))
                    .chain(node.value.clone())
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let before = node_text(&plain_tree);
    let after = node_text(&tree);
    for (key, default) in coursecraft_course::CHROME_STRINGS {
        let present = if default.contains(' ') {
            before.contains(default)
        } else {
            before.lines().any(|line| line == *default)
        };
        if !present {
            continue;
        }
        let marker = format!("[{key}]");
        assert!(
            after.contains(&marker),
            "chrome key {key} did not replace {default:?} in the access tree"
        );
        let leaked = if default.contains(' ') {
            after.contains(default)
        } else {
            after.lines().any(|line| line == *default)
        };
        assert!(!leaked, "chrome key {key} still shows {default:?}");
    }
}

#[test]
fn chrome_overrides_change_the_slide_announcement() {
    let course = chrome_overrides();
    let player = player(&course);
    let tree = tree_for(&player, false, false);
    let text = announcement(None, &tree, &player).expect("announcement");
    assert_eq!(text, "[slideAnnouncement]");
}

#[test]
fn no_learner_facing_english_default_remains_with_overrides() {
    let mut course = Course::from_json(SHOWCASE_JSON).expect("valid showcase");
    for (index, (key, _)) in coursecraft_course::CHROME_STRINGS.iter().enumerate() {
        course
            .strings
            .insert((*key).to_owned(), format!("<<{index}>>"));
    }
    let boxed: &'static Course = Box::leak(Box::new(course));
    let mut player = Player::new(boxed).expect("valid player");
    player.handle(&Input::Start);
    let slide_ids: Vec<String> = boxed.slides().map(|slide| slide.id.clone()).collect();
    // Only defaults that are unmistakably player chrome, so a slide that
    // legitimately says "up" or "down" is not a false failure.
    let defaults: Vec<&str> = coursecraft_course::CHROME_STRINGS
        .iter()
        .map(|(_, text)| *text)
        .filter(|text| text.len() >= 5)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    for slide_id in slide_ids {
        player.handle(&Input::GoTo {
            slide: slide_id.clone(),
        });
        let mut frame = PlayerFrame::new();
        let drawer = frame.drawer_open();
        frame.focus_mut().rebuild(&player, true, true, drawer);
        let items = compose(&player);
        let tree = build_access_tree(&player, &frame, &items, true, true);
        for node in &tree.nodes {
            for default in &defaults {
                // Authors label their own buttons "Submit".
                if *default == "Submit" && node.key.starts_with("object:") {
                    continue;
                }
                if !default.contains(' ') && !node.key.starts_with("chrome:") {
                    assert_ne!(
                        node.label.trim(),
                        *default,
                        "slide {slide_id} node {} leaked {default:?}",
                        node.key
                    );
                } else {
                    assert!(
                        !node.label.contains(default),
                        "slide {slide_id} node {} leaked {default:?}",
                        node.key
                    );
                }
                if let Some(hint) = &node.hint {
                    assert!(
                        !hint.contains(default),
                        "slide {slide_id} node {} hint leaked {default:?}",
                        node.key
                    );
                }
            }
        }
    }
}

#[test]
fn master_text_and_alt_text_are_read_before_the_slides_own() {
    let text = json!({
        "schema_version": 1,
        "id": "access-master",
        "title": "Access Master",
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "master": "m1",
                "objects": [text_object("own", "Slide text")]
            }]
        }],
        "masters": [{
            "id": "m1",
            "title": "Master",
            "objects": [
                text_object("mtext", "Master text"),
                {
                    "id": "mimg",
                    "kind": { "type": "image", "src": "x.png", "alt": "Master alt" },
                    "frame": { "x": 0.0, "y": 50.0, "w": 100.0, "h": 40.0 }
                },
                {
                    "id": "mdeco",
                    "kind": { "type": "text", "text": "Decorative" },
                    "frame": { "x": 0.0, "y": 100.0, "w": 100.0, "h": 40.0 },
                    "decorative": true
                }
            ]
        }]
    })
    .to_string();
    let course = Course::from_json(&text).expect("valid course");
    let player = player(&course);
    let tree = tree_for(&player, false, false);
    let labels: Vec<&str> = tree.nodes.iter().map(|node| node.label.as_str()).collect();
    let master_text = labels.iter().position(|label| *label == "Master text");
    let own_text = labels.iter().position(|label| *label == "Slide text");
    assert!(master_text.is_some() && own_text.is_some(), "{labels:?}");
    assert!(master_text < own_text, "{labels:?}");
    assert!(labels.contains(&"Master alt"));
    assert!(!labels.contains(&"Decorative"));
    assert!(
        tree.nodes
            .iter()
            .filter(|node| node.key.starts_with("master:"))
            .all(|node| node.target.is_none())
    );
}

#[test]
fn base_objects_and_question_leave_the_tree_when_a_layer_hides_the_base() {
    let course = course(json!([{
        "id": "s1",
        "title": "Slide 1",
        "duration_ms": 5000,
        "objects": [
            button_object("btn-show", "Show"),
            text_object("base-text", "Base text")
        ],
        "question": {
            "kind": "multiple_choice",
            "prompt": "Pick one",
            "choices": [
                { "id": "a", "text": "A", "correct": true },
                { "id": "b", "text": "B" }
            ]
        },
        "layers": [{
            "id": "modal",
            "name": "Modal",
            "duration_ms": 5000,
            "hide_other_layers": false,
            "hide_base_objects": true,
            "objects": [text_object("modal-text", "On the layer")],
            "triggers": []
        }],
        "triggers": [{
            "when": { "event": "click", "object": "btn-show" },
            "action": { "action": "show_layer", "layer": "modal" }
        }]
    }]));
    let mut player = player(&course);
    player.handle(&Input::Click {
        object: "btn-show".to_owned(),
    });
    assert!(player.base_objects_hidden());
    let tree = tree_for(&player, true, true);
    assert!(
        !tree
            .nodes
            .iter()
            .any(|node| node.key.starts_with("object:s1:")),
        "base content leaves the tree"
    );
    assert!(
        !tree.nodes.iter().any(|node| node.key == "prompt:s1"),
        "the base question leaves the tree"
    );
    assert!(
        tree.nodes
            .iter()
            .any(|node| node.key == "layer:s1:modal:modal-text"),
        "layer content stays"
    );
}

#[test]
fn prevent_base_clicks_removes_base_question_controls_from_the_tree() {
    let course = course(json!([{
        "id": "s1",
        "title": "Slide",
        "objects": [button_object("btn-open", "Open")],
        "question": {
            "kind": "multiple_choice",
            "prompt": "Pick one",
            "choices": [
                { "id": "a", "text": "A" },
                { "id": "b", "text": "B", "correct": true }
            ],
            "attempts": 2
        },
        "layers": [{
            "id": "modal",
            "name": "Modal",
            "prevent_base_clicks": true,
            "objects": [button_object("btn-layer", "Layer")]
        }],
        "triggers": [{
            "when": { "event": "click", "object": "btn-open" },
            "action": { "action": "show_layer", "layer": "modal" }
        }]
    }]));
    let mut player = player(&course);
    let has_choice = |tree: &AccessTree| {
        targets(tree)
            .iter()
            .any(|t| matches!(t, FocusTarget::Choice(_)))
    };
    assert!(has_choice(&tree_for(&player, false, false)));
    player.handle(&Input::Click {
        object: "btn-open".into(),
    });
    assert!(player.base_clicks_prevented());
    assert!(!has_choice(&tree_for(&player, false, false)));
}

#[test]
fn shape_text_is_the_accessible_name_and_description_wins() {
    let with_text = course(json!([{
        "id": "s1",
        "title": "Slide",
        "objects": [shape_object("shape", "Inside the shape")]
    }]));
    let first_player = player(&with_text);
    let tree = tree_for(&first_player, false, false);
    assert!(
        tree.nodes
            .iter()
            .any(|node| node.key == "object:s1:shape" && node.label == "Inside the shape"),
        "{:?}",
        tree.nodes
    );

    let described_course = course(json!([{
        "id": "s1",
        "title": "Slide",
        "objects": [{
            "id": "shape",
            "description": "Described shape",
            "kind": {
                "type": "shape",
                "shape": "rectangle",
                "fill": "#D0D7DE",
                "text": { "text": "Inside the shape" }
            },
            "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 80.0 }
        }]
    }]));
    let described_player = player(&described_course);
    let tree = tree_for(&described_player, false, false);
    assert!(
        tree.nodes
            .iter()
            .any(|node| node.key == "object:s1:shape" && node.label == "Described shape"),
        "{:?}",
        tree.nodes
    );
}

#[test]
fn table_content_is_a_table_with_rows_and_header_cells() {
    let course = course(json!([{
        "id": "s1",
        "title": "Slide",
        "objects": [table_object("scores")]
    }]));
    let player = player(&course);
    let tree = tree_for(&player, false, false);
    let table = find(&tree, |node| node.role == AccessRole::Table).expect("table node");
    assert_eq!(table.label, "Scores");
    let rows: Vec<&AccessNode> = tree
        .nodes
        .iter()
        .filter(|node| node.role == AccessRole::Row)
        .collect();
    assert_eq!(rows.len(), 2, "{:?}", tree.nodes);
    let headers: Vec<&str> = tree
        .nodes
        .iter()
        .filter(|node| node.role == AccessRole::ColumnHeader)
        .map(|node| node.label.as_str())
        .collect();
    assert_eq!(headers, vec!["Name", "Score"]);
    let cells: Vec<&str> = tree
        .nodes
        .iter()
        .filter(|node| node.role == AccessRole::Cell)
        .map(|node| node.label.as_str())
        .collect();
    assert_eq!(cells, vec!["Ada", "10"]);
}

#[test]
fn a_chart_is_a_table_of_its_data() {
    let chart = |kind: &str, series: Value| {
        json!({
            "id": "c1",
            "name": "Chart 1",
            "description": "Sales grew",
            "kind": {
                "type": "chart",
                "chart_kind": kind,
                "title": "Sales",
                "categories": ["North", "South"],
                "series": series
            },
            "frame": { "x": 0.0, "y": 0.0, "w": 400.0, "h": 200.0 }
        })
    };
    let two = json!([
        { "name": "Then", "values": [1.5, null], "color": "#2F6FEB" },
        { "name": "Now", "values": [2, -3], "color": "#10B981" }
    ]);
    let one = json!([{ "name": "Then", "values": [1, 3], "color": "#2F6FEB" }]);
    let labels = |kind: &str, series: &Value, role: AccessRole| -> Vec<String> {
        let course = course(json!([{
            "id": "s1", "title": "Slide", "objects": [chart(kind, series.clone())]
        }]));
        let player = player(&course);
        tree_for(&player, false, false)
            .nodes
            .iter()
            .filter(|node| node.role == role)
            .map(|node| node.label.clone())
            .collect()
    };
    assert_eq!(labels("column", &two, AccessRole::Table), ["Sales grew"]);
    assert_eq!(labels("column", &two, AccessRole::Row).len(), 3);
    assert_eq!(
        labels("column", &two, AccessRole::ColumnHeader),
        ["Category", "Then", "Now"]
    );
    assert_eq!(
        labels("column", &two, AccessRole::Cell),
        ["1.5", "2", "No data", "-3"]
    );
    assert_eq!(
        labels("column", &two, AccessRole::RowHeader),
        ["North", "South"]
    );
    assert_eq!(
        labels("pie", &one, AccessRole::ColumnHeader),
        ["Category", "Then", "Share"],
        "a pie also gives the share of each slice"
    );
}

#[test]
fn a_chart_with_a_click_trigger_keeps_its_table() {
    let course = course(json!([{
        "id": "s1", "title": "Slide",
        "objects": [{
            "id": "c1", "name": "Chart 1",
            "kind": {
                "type": "chart", "chart_kind": "column", "title": "Sales",
                "categories": ["North"],
                "series": [{ "name": "Now", "values": [2], "color": "#2F6FEB" }]
            },
            "frame": { "x": 0.0, "y": 0.0, "w": 400.0, "h": 200.0 }
        }],
        "triggers": [{
            "action": { "action": "jump_to_slide", "target": "next" },
            "when": { "event": "click", "object": "c1" }
        }]
    }]));
    let player = player(&course);
    let tree = tree_for(&player, false, false);
    let button = find(&tree, |n| {
        n.role == AccessRole::Button && n.label == "Sales"
    });
    assert!(button.is_some(), "{:?}", tree.nodes);
    let tables = tree.nodes.iter().filter(|n| n.role == AccessRole::Table);
    assert_eq!(tables.count(), 1);
    let cell = find(&tree, |n| n.role == AccessRole::Cell).expect("cell");
    assert_eq!(cell.label, "2");
}

#[test]
fn a_plain_header_row_is_not_bold_or_washed_but_is_still_a_header() {
    let mut table = table_object("scores");
    table["kind"]["plain_header"] = json!(true);
    let course = course(json!([{ "id": "s1", "title": "Slide", "objects": [table] }]));
    let slide = course.play_slide("s1").expect("slide");
    let (object, _) = slide.object("scores").expect("table");
    let item = crate::compose_object_with_theme(object, "normal", Some(&course.theme))
        .expect("composed table");
    let crate::Visual::Table(resolved) = item.visual else {
        panic!("expected a table");
    };
    assert!(resolved.header_row);
    for cell in &resolved.rows[0].cells {
        assert!(
            cell.text.runs.iter().all(|run| !run.bold),
            "a plain header keeps its cells' own weight"
        );
        assert_eq!(cell.fill, None, "a plain header gets no accent wash");
    }
    let player = player(&course);
    let tree = tree_for(&player, false, false);
    let headers: Vec<&str> = tree
        .nodes
        .iter()
        .filter(|node| node.role == AccessRole::ColumnHeader)
        .map(|node| node.label.as_str())
        .collect();
    assert_eq!(headers, vec!["Name", "Score"], "{:?}", tree.nodes);
}

fn input_access_course(kind: Value, variable: Value) -> Course {
    Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "input-access",
            "title": "Input Access",
            "variables": [variable],
            "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
                "id": "s1",
                "title": "Slide",
                "objects": [{
                    "id": "input",
                    "name": "My input",
                    "kind": kind,
                    "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 60.0 }
                }]
            }] }]
        })
        .to_string(),
    )
    .expect("valid input course")
}

#[test]
fn marker_is_a_button_with_expanded_state_and_reads_its_card() {
    let course = course(json!([{
        "id": "s1",
        "title": "Slide",
        "objects": [{
            "id": "marker",
            "name": "Tip marker",
            "kind": { "type": "marker", "title": "Tip", "body": "Body text" },
            "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 }
        }]
    }]));
    let mut player = player(&course);
    let tree = tree_for(&player, false, false);
    let node = find(&tree, |n| {
        n.target == Some(FocusTarget::Object("marker".into()))
    })
    .expect("marker node");
    assert_eq!(node.role, AccessRole::Button);
    assert_eq!(node.label, "Tip");
    assert_eq!(node.expanded, Some(false));
    assert!(
        !tree.nodes.iter().any(|n| n.key.starts_with("marker-card:")),
        "a closed marker exposes no card text"
    );

    player.handle(&Input::MarkerToggled {
        object: "marker".into(),
    });
    let tree = tree_for(&player, false, false);
    let node = find(&tree, |n| {
        n.target == Some(FocusTarget::Object("marker".into()))
    })
    .expect("marker node");
    assert_eq!(node.expanded, Some(true));
    let card = find(&tree, |n| n.key.starts_with("marker-card:")).expect("open marker card text");
    assert_eq!(card.role, AccessRole::Text);
    assert_eq!(card.label, "Tip\nBody text");
}

#[test]
fn a_child_scrolled_out_of_a_panel_is_not_announced_until_it_is_in_view() {
    let course = course(json!([{
        "id": "s1",
        "title": "Slide",
        "objects": [
            { "id": "panel",
              "kind": { "type": "scroll_panel", "content_height": 600.0 },
              "frame": { "x": 100.0, "y": 100.0, "w": 300.0, "h": 200.0 } },
            { "id": "child", "panel": "panel", "name": "Child",
              "kind": { "type": "button", "label": "Child" },
              "frame": { "x": 120.0, "y": 500.0, "w": 100.0, "h": 50.0 } }
        ]
    }]));
    let mut player = player(&course);
    let tree = tree_for(&player, false, false);
    assert!(
        !tree
            .nodes
            .iter()
            .any(|n| n.target == Some(FocusTarget::Object("child".into()))),
        "a child wholly outside the viewport is not announced"
    );

    player.handle(&Input::PanelScrolled {
        object: "panel".into(),
        offset: 400.0,
    });
    let tree = tree_for(&player, false, false);
    assert!(
        tree.nodes
            .iter()
            .any(|n| n.target == Some(FocusTarget::Object("child".into()))),
        "the scrolled-in child is announced"
    );
}

#[test]
fn text_entry_is_a_text_box_with_its_variable_value() {
    let course = input_access_course(
        json!({ "type": "text_entry", "variable": "name", "placeholder": "Your name", "max_chars": 20 }),
        json!({ "name": "name", "value": "Ada" }),
    );
    let entry_player = player(&course);
    let tree = tree_for(&entry_player, false, false);
    let node = find(&tree, |n| {
        n.target == Some(FocusTarget::Object("input".into()))
    })
    .expect("input node");
    assert_eq!(node.role, AccessRole::TextBox);
    assert_eq!(node.label, "My input");
    assert_eq!(node.value.as_deref(), Some("Ada"));

    let course = input_access_course(
        json!({ "type": "text_entry", "variable": "name", "multiline": true }),
        json!({ "name": "name", "value": "a\nb" }),
    );
    let multiline = player(&course);
    let tree = tree_for(&multiline, false, false);
    let node = find(&tree, |n| {
        n.target == Some(FocusTarget::Object("input".into()))
    })
    .expect("input node");
    assert_eq!(node.role, AccessRole::TextArea);
}

#[test]
fn sliders_and_dials_report_their_range() {
    for kind in [
        json!({ "type": "slider", "variable": "n", "min": 0, "max": 10, "step": 1 }),
        json!({ "type": "dial", "variable": "n", "min": 0, "max": 10, "step": 1 }),
    ] {
        let course = input_access_course(kind, json!({ "name": "n", "value": 4 }));
        let tree = tree_for(&player(&course), false, false);
        let node = find(&tree, |n| {
            n.target == Some(FocusTarget::Object("input".into()))
        })
        .expect("input node");
        assert_eq!(node.role, AccessRole::Slider);
        assert_eq!(node.value.as_deref(), Some("4"));
        assert_eq!(
            node.options,
            vec![
                ("min".to_owned(), "0".to_owned()),
                ("max".to_owned(), "10".to_owned()),
                ("now".to_owned(), "4".to_owned())
            ]
        );
    }
}

#[test]
fn checkbox_and_radio_group_announce_state_and_options() {
    let course = input_access_course(
        json!({ "type": "checkbox", "variable": "on", "label": "Agree" }),
        json!({ "name": "on", "value": true }),
    );
    let tree = tree_for(&player(&course), false, false);
    let node = find(&tree, |n| {
        n.target == Some(FocusTarget::Object("input".into()))
    })
    .expect("checkbox node");
    assert_eq!(node.role, AccessRole::Checkbox);
    assert_eq!(node.checked, Some(true));

    let course = input_access_course(
        json!({ "type": "radio_group", "variable": "choice", "options": [
            { "label": "A", "value": "a" },
            { "label": "B", "value": "b" }
        ] }),
        json!({ "name": "choice", "value": "b" }),
    );
    let tree = tree_for(&player(&course), false, false);
    let node = find(&tree, |n| {
        n.target == Some(FocusTarget::Object("input".into()))
    })
    .expect("radio node");
    assert_eq!(node.role, AccessRole::RadioGroup);
    assert_eq!(node.value.as_deref(), Some("b"));
    assert_eq!(
        node.options,
        vec![
            ("a".to_owned(), "A".to_owned()),
            ("b".to_owned(), "B".to_owned())
        ]
    );
}

#[test]
fn lightbox_is_a_modal_dialog_labelled_by_its_slide_title() {
    let course = course(json!([
        {
            "id": "base",
            "title": "Base",
            "objects": [
                { "id": "open", "kind": { "type": "button", "label": "Open" }, "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 40.0 } }
            ],
            "triggers": [{
                "action": { "action": "lightbox_slide", "slide": "box" },
                "when": { "event": "click", "object": "open" }
            }]
        },
        {
            "id": "box",
            "title": "Box Title",
            "objects": [
                { "id": "box-btn", "kind": { "type": "button", "label": "Box" }, "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 40.0 } }
            ]
        }
    ]));
    let mut player = player(&course);
    player.handle(&Input::Click {
        object: "open".into(),
    });
    let tree = tree_for(&player, true, true);
    let dialog = tree
        .nodes
        .iter()
        .find(|node| node.role == AccessRole::Dialog)
        .expect("lightbox dialog node");
    assert_eq!(dialog.label, "Box Title");
    assert!(
        tree.nodes.iter().any(|node| node.label == "Close lightbox"),
        "close button is read inside the dialog"
    );
}

#[test]
fn draggable_objects_are_buttons_with_a_drag_hint() {
    let course = course(json!([{
        "id": "s1",
        "title": "Slide",
        "objects": [
            { "id": "card", "name": "Card",
              "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
              "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 },
              "drag": { "targets": ["bin"] } },
            { "id": "bin", "name": "Bin",
              "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
              "frame": { "x": 200.0, "y": 0.0, "w": 80.0, "h": 80.0 } }
        ]
    }]));
    let player = player(&course);
    let tree = tree_for(&player, false, false);
    let node = tree
        .nodes
        .iter()
        .find(|node| node.key.starts_with("drag:"))
        .expect("draggable node uses the drag key so the live region sees it");
    assert_eq!(node.role, AccessRole::Button);
    assert_eq!(node.label, "Card");
    assert_eq!(node.pressed, Some(false));
    assert_eq!(node.hint.as_deref(), Some(course.chrome_string("dragHint")));
}

#[test]
fn timer_and_progress_meter_are_announced_with_their_values() {
    let text = json!({
        "schema_version": 1,
        "id": "access-timer",
        "title": "Timer access",
        "variables": [{ "name": "n", "value": 50 }],
        "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
            "id": "s1",
            "title": "Slide",
            "duration_ms": 300000,
            "objects": [
                { "id": "t1", "name": "Countdown",
                  "kind": { "type": "timer", "duration_ms": 90000 },
                  "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 60.0 } },
                { "id": "m1", "name": "Progress",
                  "kind": { "type": "progress_meter", "variable": "n", "min": 0, "max": 100 },
                  "frame": { "x": 0.0, "y": 80.0, "w": 200.0, "h": 40.0 } }
            ]
        }] }]
    })
    .to_string();
    let course = Course::from_json(&text).expect("valid course");
    let mut player = player(&course);
    // 30 seconds in: 60 seconds left on the timer.
    player.handle(&Input::Tick { ms: 30000 });
    let tree = tree_for(&player, false, false);

    let timer = tree
        .nodes
        .iter()
        .find(|node| node.role == AccessRole::Timer)
        .expect("timer node");
    assert_eq!(timer.label, "Countdown");
    assert_eq!(timer.value.as_deref(), Some("01:00"));

    let meter = tree
        .nodes
        .iter()
        .find(|node| node.role == AccessRole::ProgressBar)
        .expect("progress bar node");
    assert_eq!(meter.label, "Progress");
    assert_eq!(meter.value.as_deref(), Some("50%"));
    assert_eq!(
        meter.options,
        vec![
            ("min".to_owned(), "0".to_owned()),
            ("max".to_owned(), "100".to_owned()),
            ("now".to_owned(), "50".to_owned()),
        ]
    );
}

#[test]
fn a_timer_is_announced_at_each_minute_and_in_the_last_ten_seconds_only() {
    let text = json!({
        "schema_version": 1,
        "id": "access-timer-announce",
        "title": "Timer announce",
        "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
            "id": "s1",
            "title": "Slide",
            "duration_ms": 300000,
            "objects": [
                { "id": "t1", "name": "Countdown",
                  "kind": { "type": "timer", "duration_ms": 130000 },
                  "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 60.0 } }
            ]
        }] }]
    })
    .to_string();
    let course = Course::from_json(&text).expect("valid course");
    let mut player = player(&course);
    let mut previous = tree_for(&player, false, false);
    // Tick in one-second steps and record which values get announced.
    let mut announced = Vec::new();
    for _ in 0..125 {
        player.handle(&Input::Tick { ms: 1000 });
        let tree = tree_for(&player, false, false);
        if let Some(text) = announcement(Some(&previous), &tree, &player) {
            // Skip the slide announcement for the first tree.
            if text.contains("Countdown") {
                announced.push(text);
            }
        }
        previous = tree;
    }
    // 130s down to 5s: whole minutes are 120, 60 and the last 10 seconds
    // 10..5 -- never one announcement per tick.
    assert_eq!(
        announced,
        vec![
            "Countdown: 02:00".to_owned(),
            "Countdown: 01:00".to_owned(),
            "Countdown: 00:10".to_owned(),
            "Countdown: 00:09".to_owned(),
            "Countdown: 00:08".to_owned(),
            "Countdown: 00:07".to_owned(),
            "Countdown: 00:06".to_owned(),
            "Countdown: 00:05".to_owned(),
        ]
    );
}

#[test]
fn gb_09_interactive_group_single_button_access_node() {
    // Case 1: Interactive group of rect + decorative icon + "BACK" text box
    // (no group.name / group.description -> derives "BACK", skips decorative icon,
    // emits one Button node with union bounds & checked toggle, zero member content nodes).
    let raw = json!({
        "schema_version": 1,
        "id": "gb-09",
        "title": "GB-09 Interactive Group Access",
        "variables": [{ "name": "dest", "value": "Menu" }],
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Group Access",
                "groups": [{
                    "id": "g-back",
                    "interactive": true
                }],
                "objects": [
                    {
                        "id": "outside",
                        "kind": { "type": "text", "text": "Slide body" },
                        "frame": { "x": 10.0, "y": 10.0, "w": 200.0, "h": 30.0 }
                    },
                    {
                        "id": "m-bg",
                        "name": "Rectangle 1",
                        "group": "g-back",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#224488" },
                        "frame": { "x": 40.0, "y": 80.0, "w": 160.0, "h": 60.0 },
                        "states": [
                            {
                                "name": "hover",
                                "fill": "#3366AA",
                                "extras": [{
                                    "id": "extra-glow",
                                    "frame": { "x": -100.0, "y": -100.0, "w": 500.0, "h": 500.0 },
                                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" }
                                }]
                            },
                            { "name": "selected", "fill": "#118844" }
                        ]
                    },
                    {
                        "id": "m-icon",
                        "name": "Back Icon",
                        "group": "g-back",
                        "decorative": true,
                        "kind": { "type": "image", "src": "arrow.png", "alt": "Should not appear" },
                        "frame": { "x": 50.0, "y": 95.0, "w": 24.0, "h": 24.0 }
                    },
                    {
                        "id": "m-label",
                        "name": "Back Text",
                        "group": "g-back",
                        "kind": { "type": "text", "text": "BACK" },
                        "frame": { "x": 80.0, "y": 95.0, "w": 140.0, "h": 30.0 }
                    }
                ]
            }]
        }]
    })
    .to_string();
    let course = Course::from_json(&raw).expect("valid gb-09 course");
    let mut p = player(&course);
    let mut frame = PlayerFrame::new();
    let drawer = frame.drawer_open();
    frame.focus_mut().rebuild(&p, false, false, drawer);
    // Hover items include the oversized state extra on m-bg to confirm union rect ignores extras.
    let items = crate::compose::compose_with_pointer(&p, Some("g-back"), None);
    let tree = build_access_tree(&p, &frame, &items, false, false);

    assert_eq!(
        targets(&tree),
        frame.focus().list().to_vec(),
        "interactive order must match focus manager"
    );
    let group_nodes: Vec<&AccessNode> = tree
        .nodes
        .iter()
        .filter(|n| n.target == Some(FocusTarget::Object("g-back".into())))
        .collect();
    assert_eq!(group_nodes.len(), 1, "exactly one AccessNode for g-back");
    let node = group_nodes[0];
    assert_eq!(node.key, "group:s1:g-back");
    assert_eq!(node.role, AccessRole::Button);
    assert_eq!(node.label, "BACK");
    assert_eq!(node.checked, Some(false));
    assert_eq!(
        node.rect,
        egui::Rect::from_min_max(egui::pos2(40.0, 80.0), egui::pos2(220.0, 140.0))
    );

    // Zero standalone content nodes for any member of g-back.
    for member_id in ["m-bg", "m-icon", "m-label"] {
        assert!(
            !tree.nodes.iter().any(|n| n.key.contains(member_id)),
            "member {member_id} must not emit a standalone AccessNode: {:?}",
            tree.nodes
        );
    }
    assert!(
        !tree
            .nodes
            .iter()
            .any(|n| n.role == AccessRole::Text && n.label == "BACK"),
        "member text must not be duplicated outside button"
    );
    assert!(
        !tree
            .nodes
            .iter()
            .any(|n| n.label.contains("Should not appear")),
        "decorative member icon must not be read"
    );
    assert!(
        tree.nodes
            .iter()
            .any(|n| n.role == AccessRole::Text && n.label == "Slide body"),
        "unrelated content outside group is still read"
    );

    // Clicking g-back toggles checked from Some(false) to Some(true) and back.
    p.handle(&Input::Click {
        object: "g-back".into(),
    });
    let tree_selected = tree_for(&p, false, false);
    let selected_node = find(&tree_selected, |n| {
        n.target == Some(FocusTarget::Object("g-back".into()))
    })
    .expect("group node after click");
    assert_eq!(selected_node.checked, Some(true));

    p.handle(&Input::Click {
        object: "g-back".into(),
    });
    let tree_unselected = tree_for(&p, false, false);
    let unselected_node = find(&tree_unselected, |n| {
        n.target == Some(FocusTarget::Object("g-back".into()))
    })
    .expect("group node after second click");
    assert_eq!(unselected_node.checked, Some(false));

    // Case 2: Explicit group.name with %var% substitution (and no selected state -> checked None).
    let mut name_course = course.clone();
    name_course.scenes[0].slides[0].groups[0].name = "Back to %dest%".to_owned();
    name_course.scenes[0].slides[0].objects[1].states.clear();
    let p_name = player(&name_course);
    let tree_name = tree_for(&p_name, false, false);
    let node_name = find(&tree_name, |n| {
        n.target == Some(FocusTarget::Object("g-back".into()))
    })
    .expect("group node with name");
    assert_eq!(node_name.label, "Back to Menu");
    assert_eq!(node_name.checked, None);

    // Case 3: Explicit group.description with %var% overrides group.name.
    let mut desc_course = name_course.clone();
    desc_course.scenes[0].slides[0].groups[0].description =
        Some("Return directly to %dest%".to_owned());
    let p_desc = player(&desc_course);
    let tree_desc = tree_for(&p_desc, false, false);
    let node_desc = find(&tree_desc, |n| {
        n.target == Some(FocusTarget::Object("g-back".into()))
    })
    .expect("group node with description");
    assert_eq!(node_desc.label, "Return directly to Menu");

    // Case 4: Fallback to group.id when description, name, and member text/alt are all empty,
    // plus explicit focus_order and a visible-layer interactive group.
    let raw_fallback = json!({
        "schema_version": 1,
        "id": "gb-09-fallback",
        "title": "GB-09 Fallback & Layer",
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "groups": [{
                    "id": "g-empty",
                    "interactive": true,
                    "focus_order": 1
                }],
                "objects": [
                    {
                        "id": "b-after",
                        "kind": { "type": "button", "label": "After" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 80.0, "h": 30.0 }
                    },
                    {
                        "id": "m-plain",
                        "group": "g-empty",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#224488" },
                        "frame": { "x": 100.0, "y": 50.0, "w": 60.0, "h": 40.0 }
                    }
                ],
                "layers": [{
                    "id": "l1",
                    "name": "Layer 1",
                    "groups": [{
                        "id": "g-layer",
                        "interactive": true
                    }],
                    "objects": [
                        {
                            "id": "lm-bg",
                            "group": "g-layer",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#333333" },
                            "frame": { "x": 200.0, "y": 50.0, "w": 100.0, "h": 40.0 }
                        },
                        {
                            "id": "lm-txt",
                            "group": "g-layer",
                            "kind": { "type": "text", "text": "LAYER GO" },
                            "frame": { "x": 210.0, "y": 55.0, "w": 80.0, "h": 30.0 }
                        }
                    ]
                }],
                "triggers": [{
                    "when": { "event": "timeline_starts" },
                    "action": { "action": "show_layer", "layer": "l1" }
                }]
            }]
        }]
    })
    .to_string();
    let fallback_course = Course::from_json(&raw_fallback).expect("valid fallback course");
    let p_fallback = player(&fallback_course);
    let mut frame_fb = PlayerFrame::new();
    frame_fb
        .focus_mut()
        .rebuild(&p_fallback, false, false, false);
    let items_fb = compose(&p_fallback);
    let tree_fb = build_access_tree(&p_fallback, &frame_fb, &items_fb, false, false);

    assert_eq!(targets(&tree_fb), frame_fb.focus().list().to_vec());
    let empty_node = find(&tree_fb, |n| {
        n.target == Some(FocusTarget::Object("g-empty".into()))
    })
    .expect("g-empty node");
    assert_eq!(empty_node.label, "Button");
    assert_eq!(empty_node.role, AccessRole::Button);

    let layer_node = find(&tree_fb, |n| {
        n.target == Some(FocusTarget::Object("g-layer".into()))
    })
    .expect("g-layer node");
    assert_eq!(layer_node.key, "group:s1:g-layer");
    assert_eq!(layer_node.label, "LAYER GO");
    assert_eq!(layer_node.role, AccessRole::Button);
    assert!(
        !tree_fb
            .nodes
            .iter()
            .any(|n| n.key.contains("lm-bg") || n.key.contains("lm-txt")),
        "layer interactive group members must not emit standalone content nodes"
    );
}

// ---- Neon accessibility verification (N112, N114, N117) ----

fn course_with_vars(slides: Value) -> Course {
    let text = json!({
        "schema_version": 1,
        "id": "access-test",
        "title": "Access Test",
        "variables": [{ "name": "v", "value": "" }, { "name": "w", "value": "" }],
        "scenes": [{ "id": "sc", "title": "Scene", "slides": slides }]
    })
    .to_string();
    Course::from_json(&text).expect("valid course")
}

#[test]
fn n112_off_timing_text_link_is_not_offered() {
    let c = course(json!([{
        "id": "s1",
        "title": "S",
        "objects": [{
            "id": "late",
            "timing": { "start_ms": 60000, "end_ms": 70000 },
            "kind": { "type": "text", "text": "Late", "runs": [
                { "text": "Late", "link": { "type": "url", "url": "https://x.invalid" } }
            ] },
            "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 40.0 }
        }]
    }]));
    let tree = tree_for(&player(&c), true, true);
    assert!(
        !tree.nodes.iter().any(|n| n.role == AccessRole::Link),
        "{:?}",
        tree.nodes
    );
}

#[test]
fn n112_ended_card_is_read_and_hides_the_slide() {
    let c = course_with_vars(json!([{ "id": "s1", "title": "S", "objects": [
        { "id": "entry", "kind": { "type": "text_entry", "variable": "v" },
          "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 40.0 } }
    ] }]));
    let p = player(&c);
    let mut frame = PlayerFrame::new();
    frame.ended = true;
    let items = compose(&p);
    let tree = build_access_tree(&p, &frame, &items, true, true);
    assert!(
        tree.nodes.iter().any(|n| n.label == "Course complete"),
        "{:?}",
        tree.nodes
    );
    assert!(
        !tree.nodes.iter().any(|n| n.role == AccessRole::TextBox),
        "{:?}",
        tree.nodes
    );
}

#[test]
fn n112_disabled_text_entry_is_marked_as_a_disabled_input() {
    let c = course_with_vars(json!([{ "id": "s1", "title": "S", "objects": [
        { "id": "off", "initial_state": "disabled", "states": [{ "name": "disabled" }],
          "kind": { "type": "text_entry", "variable": "v" },
          "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 40.0 } },
        { "id": "on", "kind": { "type": "text_entry", "variable": "w" },
          "frame": { "x": 0.0, "y": 60.0, "w": 200.0, "h": 40.0 } }
    ] }]));
    let tree = tree_for(&player(&c), true, true);
    let boxes: Vec<_> = tree
        .nodes
        .iter()
        .filter(|n| n.role == AccessRole::TextBox)
        .collect();
    assert_eq!(boxes.len(), 2, "{:?}", tree.nodes);
    assert!(
        boxes
            .iter()
            .any(|n| n.is_disabled_input() && n.key.ends_with(":off")),
        "{boxes:?}"
    );
    assert!(
        boxes
            .iter()
            .any(|n| !n.is_disabled_input() && n.key.ends_with(":on")),
        "{boxes:?}"
    );
}

#[test]
fn n114_drag_held_ignores_toggle_buttons_that_use_pressed() {
    use super::{AccessRole, drag_is_held};
    let node = |key: &str, pressed: Option<bool>| AccessNode {
        key: key.to_owned(),
        role: AccessRole::Button,
        label: String::new(),
        value: None,
        options: Vec::new(),
        checked: None,
        pressed,
        expanded: None,
        hint: None,
        parent: None,
        labelled_by: None,
        described_by: None,
        radio_group: None,
        disabled: false,
        current: false,
        target: None,
        rect: egui::Rect::NOTHING,
        screen: false,
        lang: None,
    };
    let tree = |nodes| AccessTree {
        title: String::new(),
        nodes,
        question_answer: None,
    };
    assert!(!drag_is_held(&tree(vec![node(
        "chrome:captions",
        Some(true)
    )])));
    assert!(drag_is_held(&tree(vec![node("drag:s1:d1", Some(true))])));
    assert!(!drag_is_held(&tree(vec![node("drag:s1:d1", Some(false))])));
}

#[test]
fn n114_dom_keys_reach_links_lists_scroll_panels_and_key_triggers() {
    use super::{DomKeyAction, dom_key_action, map_dom_key};
    use egui::Key;
    let obj = FocusTarget::Object("o".into());
    let link = FocusTarget::Link {
        object: "o".into(),
        index: 0,
        link: coursecraft_course::Link::Url { url: String::new() },
    };
    assert_eq!(map_dom_key("k"), Some(Key::K));
    assert_eq!(map_dom_key("K"), Some(Key::K));
    assert_eq!(map_dom_key("7"), Some(Key::Num7));
    assert_eq!(map_dom_key("PageDown"), Some(Key::PageDown));
    assert_eq!(map_dom_key("F5"), None);
    // A link has no native Enter, so the layer activates it.
    assert_eq!(
        dom_key_action(
            AccessRole::Link,
            "link:s:o:0",
            &link,
            Key::Enter,
            false,
            false,
            false
        ),
        DomKeyAction::Activate
    );
    assert_eq!(
        dom_key_action(
            AccessRole::ListItem,
            "x",
            &obj,
            Key::Space,
            false,
            false,
            false
        ),
        DomKeyAction::Activate
    );
    // A scroll panel gets arrows and paging.
    assert_eq!(
        dom_key_action(
            AccessRole::Button,
            "scroll:s:o",
            &obj,
            Key::PageDown,
            false,
            false,
            false
        ),
        DomKeyAction::Forward
    );
    assert_eq!(
        dom_key_action(
            AccessRole::Button,
            "object:s:o",
            &obj,
            Key::PageDown,
            false,
            false,
            false
        ),
        DomKeyAction::Ignore
    );
    // A draggable object is picked up with Space, like a drag item.
    assert_eq!(
        dom_key_action(
            AccessRole::Button,
            "drag:s:o",
            &obj,
            Key::Space,
            false,
            false,
            false
        ),
        DomKeyAction::Forward
    );
    // Letters reach key triggers, but never while typing or with a shortcut.
    assert_eq!(
        dom_key_action(
            AccessRole::Button,
            "object:s:o",
            &obj,
            Key::K,
            false,
            false,
            false
        ),
        DomKeyAction::Forward
    );
    assert_eq!(
        dom_key_action(AccessRole::TextBox, "k", &obj, Key::K, false, false, false),
        DomKeyAction::Ignore
    );
    assert_eq!(
        dom_key_action(
            AccessRole::Button,
            "object:s:o",
            &obj,
            Key::K,
            false,
            true,
            false
        ),
        DomKeyAction::Ignore
    );
}

#[test]
fn n117_drag_item_label_includes_state_badge_text() {
    let c = course(json!([{
        "id": "s1",
        "title": "S",
        "objects": [
            { "id": "d1", "initial_state": "done",
              "kind": { "type": "shape", "shape": "rectangle", "fill": "#2266CC",
                        "text": { "text": "Piece" } },
              "frame": { "x": 20.0, "y": 20.0, "w": 80.0, "h": 40.0 },
              "states": [{ "name": "done", "extras": [{
                  "id": "badge",
                  "frame": { "x": 60.0, "y": -8.0, "w": 24.0, "h": 24.0 },
                  "kind": { "type": "text", "text": "Placed" }
              }] }] },
            { "id": "t1", "kind": { "type": "shape", "shape": "rectangle", "fill": "#EEEEEE" },
              "frame": { "x": 300.0, "y": 20.0, "w": 120.0, "h": 80.0 } }
        ],
        "question": {
            "kind": "drag_drop", "prompt": "Drag", "choices": [],
            "drag_items": [{ "item": "d1", "target": "t1" }],
            "drop_targets": ["t1"]
        }
    }]));
    let tree = tree_for(&player(&c), true, true);
    let node = tree
        .nodes
        .iter()
        .find(|n| n.target == Some(FocusTarget::DragItem("d1".into())))
        .expect("drag node");
    assert!(node.label.contains("Placed"), "{:?}", node.label);
}

#[test]
fn m50_s3_play_pause_has_no_pressed_state() {
    let c = course(json!([{ "id": "s1", "title": "S", "objects": [] }]));
    let tree = tree_for(&player(&c), true, true);
    let play_pause = tree
        .nodes
        .iter()
        .find(|n| n.target == Some(FocusTarget::Chrome(crate::focus::ChromeButton::PlayPause)))
        .expect("PlayPause node");
    assert_eq!(play_pause.pressed, None);
}

#[test]
fn m50_s3_access_aria_helpers_preserve_glossary_values_hints_and_button_checked() {
    assert_eq!(
        super::access_aria_description(AccessRole::ListItem, Some("A short definition"), None),
        Some("A short definition".to_owned())
    );
    assert_eq!(
        super::access_aria_description(AccessRole::Button, Some("Correct"), Some("Drag to target")),
        Some("Correct. Drag to target".to_owned())
    );
    assert_eq!(
        super::access_aria_description(AccessRole::Radio, Some("Incorrect"), None),
        Some("Incorrect".to_owned())
    );
    assert_eq!(
        super::access_aria_description(AccessRole::Slider, Some("50%"), Some("Seek")),
        Some("Seek".to_owned())
    );
    assert_eq!(
        super::access_aria_pressed(AccessRole::Button, None, Some(true)),
        Some(true)
    );
    assert_eq!(
        super::access_aria_pressed(AccessRole::Button, None, Some(false)),
        Some(false)
    );
    assert_eq!(
        super::access_aria_pressed(AccessRole::Checkbox, None, Some(true)),
        None
    );
}

#[test]
fn m50_s3_ended_card_exposes_start_over_button_when_can_restart() {
    let c = course(json!([{ "id": "s1", "title": "S", "objects": [] }]));
    let p = player(&c);
    let mut frame = PlayerFrame::new();
    frame.ended = true;
    frame.can_restart = false;
    let tree = build_access_tree(&p, &frame, &[], true, true);
    assert!(
        !tree
            .nodes
            .iter()
            .any(|n| n.target == Some(FocusTarget::Chrome(crate::focus::ChromeButton::StartOver))),
        "Start over node must not appear when can_restart is false"
    );

    frame.can_restart = true;
    let tree = build_access_tree(&p, &frame, &[], true, true);
    let start_over = tree
        .nodes
        .iter()
        .find(|n| n.target == Some(FocusTarget::Chrome(crate::focus::ChromeButton::StartOver)))
        .expect("Start over node when can_restart is true");
    assert_eq!(start_over.role, AccessRole::Button);
    assert!(
        start_over.screen,
        "chrome_rect is in screen coordinates; screen must be true so DOM apply_rect does not double-transform it"
    );
}

fn step_focus(
    ctx: &egui::Context,
    frame: &mut PlayerFrame,
    player: &Player<'_>,
    events: Vec<egui::Event>,
) -> Vec<Input> {
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(800.0, 450.0),
        )),
        events,
        ..Default::default()
    };
    let mut inputs = Vec::new();
    let mut drawer = frame.drawer_open();
    let full = ctx.run_ui(raw, |ui| {
        inputs = frame
            .focus_mut()
            .update(ui, player, true, true, &mut drawer, None);
    });
    full.drop_without_applying_deltas();
    inputs
}

fn key_press(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

#[test]
fn m67_s1_sync_focus_and_recompose_announces_drop_same_frame() {
    let c = course(json!([{
        "id": "s1",
        "title": "Drag",
        "objects": [
            {
                "id": "item",
                "kind": { "type": "text", "text": "Apple" },
                "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 40.0 }
            },
            {
                "id": "other",
                "kind": { "type": "text", "text": "Grain" },
                "frame": { "x": 150.0, "y": 0.0, "w": 100.0, "h": 40.0 }
            },
            {
                "id": "target",
                "kind": { "type": "text", "text": "Fruit" },
                "frame": { "x": 300.0, "y": 0.0, "w": 100.0, "h": 40.0 }
            }
        ],
        "question": {
            "kind": "drag_drop",
            "prompt": "Drag",
            "choices": [],
            "drag_items": [{ "item": "item", "target": "target" }],
            "drop_targets": ["other", "target"]
        }
    }]));
    let mut p = player(&c);
    let ctx = egui::Context::default();
    let mut frame = PlayerFrame::new();
    frame
        .focus_mut()
        .external(crate::focus::ExternalFocus::Focused(FocusTarget::DragItem(
            "item".into(),
        )));
    let _ = step_focus(&ctx, &mut frame, &p, Vec::new());

    // Pick up the drag item, then arrow onto "target".
    let pickup_inputs = step_focus(&ctx, &mut frame, &p, vec![key_press(egui::Key::Space)]);
    assert!(
        matches!(
            pickup_inputs.as_slice(),
            [Input::DragOver { item, target: Some(_) }] if item == "item"
        ),
        "{pickup_inputs:?}"
    );
    let _ = step_focus(&ctx, &mut frame, &p, vec![key_press(egui::Key::ArrowRight)]);
    let held_items = compose(&p);
    let held_tree = build_access_tree(&p, &frame, &held_items, true, true);

    // Drop on "target": FocusManager clears its drag state and emits Input::DragDropped.
    let drop_inputs = step_focus(&ctx, &mut frame, &p, vec![key_press(egui::Key::Space)]);
    assert!(
        matches!(
            drop_inputs.as_slice(),
            [Input::DragDropped {
                item,
                target: Some(target),
                ..
            }] if item == "item" && target == "target"
        ),
        "expected DragDropped onto target, got {drop_inputs:?}"
    );
    for input in &drop_inputs {
        p.handle(input);
    }

    // Same-frame post-paint sync_focus + compose must announce the drop immediately.
    frame.sync_focus(&p, true, true);
    let recomposed = compose(&p);
    let dropped_tree = build_access_tree(&p, &frame, &recomposed, true, true);
    let spoken = announcement(Some(&held_tree), &dropped_tree, &p);
    assert!(
        spoken
            .as_deref()
            .is_some_and(|text| text.contains("dropped on") && text.contains("Fruit")),
        "expected drop announcement on same frame, got {spoken:?}"
    );
}

#[test]
fn m67_s1_sync_focus_and_recompose_announces_new_layer_same_frame() {
    let c = course(json!([{
        "id": "s1",
        "title": "Layers",
        "objects": [{
            "id": "btn",
            "kind": { "type": "button", "label": "Show tip" },
            "frame": { "x": 0.0, "y": 0.0, "w": 120.0, "h": 40.0 }
        }],
        "layers": [{
            "id": "tip",
            "name": "Tip",
            "objects": [
                text_object("tip-text", "Layer hint"),
                {
                    "id": "tip-close",
                    "kind": { "type": "button", "label": "Close tip" },
                    "frame": { "x": 0.0, "y": 80.0, "w": 120.0, "h": 40.0 }
                }
            ]
        }],
        "triggers": [{
            "when": { "event": "click", "object": "btn" },
            "action": { "action": "show_layer", "layer": "tip" }
        }]
    }]));
    let mut p = player(&c);
    let mut frame = PlayerFrame::new();
    frame.sync_focus(&p, true, true);
    assert_eq!(
        frame.focus().focused(),
        Some(&FocusTarget::Object("btn".into()))
    );
    let before_items = compose(&p);
    let before_tree = build_access_tree(&p, &frame, &before_items, true, true);

    p.handle(&Input::Click {
        object: "btn".into(),
    });
    // Without recomposing, the newly shown layer's text is missing from stale items.
    let stale_tree = build_access_tree(&p, &frame, &before_items, true, true);
    assert_eq!(announcement(Some(&before_tree), &stale_tree, &p), None);

    frame.sync_focus(&p, true, true);
    assert_eq!(
        frame.focus().focused(),
        Some(&FocusTarget::Object("tip-close".into())),
        "sync_focus must move FocusManager onto the newly shown layer on the same frame"
    );
    let recomposed = compose(&p);
    let after_tree = build_access_tree(&p, &frame, &recomposed, true, true);

    assert_eq!(
        announcement(Some(&before_tree), &after_tree, &p).as_deref(),
        Some("Layer hint")
    );
}

#[test]
fn m67_s1_sync_focus_after_slide_jump_updates_heading() {
    let c = course(json!([
        {
            "id": "s1",
            "title": "First",
            "objects": [{
                "id": "b1",
                "kind": { "type": "button", "label": "First action" },
                "frame": { "x": 0.0, "y": 0.0, "w": 120.0, "h": 40.0 }
            }]
        },
        {
            "id": "s2",
            "title": "Second",
            "objects": [{
                "id": "b2",
                "kind": { "type": "button", "label": "Second action" },
                "frame": { "x": 0.0, "y": 0.0, "w": 120.0, "h": 40.0 }
            }]
        }
    ]));
    let mut p = player(&c);
    let mut frame = PlayerFrame::new();
    frame.sync_focus(&p, true, true);
    assert_eq!(
        frame.focus().focused(),
        Some(&FocusTarget::Object("b1".into()))
    );
    let before_items = compose(&p);
    let before_tree = build_access_tree(&p, &frame, &before_items, true, true);

    p.handle(&Input::Next);
    frame.sync_focus(&p, true, true);
    assert_eq!(
        frame.focus().focused(),
        Some(&FocusTarget::Object("b2".into())),
        "sync_focus must rebuild FocusManager for the new slide on the same frame"
    );
    let recomposed = compose(&p);
    let after_tree = build_access_tree(&p, &frame, &recomposed, true, true);

    assert!(
        after_tree
            .nodes
            .iter()
            .any(|n| n.role == AccessRole::Heading && n.label == "Second"),
        "expected Second heading in {:#?}",
        after_tree.nodes
    );
    let spoken = announcement(Some(&before_tree), &after_tree, &p);
    assert!(
        spoken.as_deref().is_some_and(|s| s.contains("Second")),
        "expected slide announcement containing Second, got {spoken:?}"
    );
}

#[test]
fn m67_s4_mc_tf_likert_choices_nest_in_radiogroup_with_shared_name() {
    let cases = [
        (
            "mc",
            json!({
                "kind": "multiple_choice",
                "prompt": "Pick one",
                "choices": [
                    { "id": "a", "text": "Alpha", "correct": true },
                    { "id": "b", "text": "Beta", "correct": false }
                ]
            }),
        ),
        (
            "tf",
            json!({
                "kind": "true_false",
                "prompt": "Is sky blue?",
                "choices": [
                    { "id": "t", "text": "True", "correct": true },
                    { "id": "f", "text": "False", "correct": false }
                ]
            }),
        ),
        (
            "likert",
            json!({
                "kind": "likert",
                "prompt": "How satisfied?",
                "choices": [
                    { "id": "1", "text": "Low" },
                    { "id": "2", "text": "High" }
                ]
            }),
        ),
    ];

    for (slide_id, question) in cases {
        let c = course(json!([{
            "id": slide_id,
            "title": "Question",
            "question": question
        }]));
        let p = player(&c);
        let tree = tree_for(&p, false, false);

        let group_key = format!("choice-group:{slide_id}");
        let prompt_key = format!("prompt:{slide_id}");
        let expected_prompt_id = format!("cc-prompt-{slide_id}");
        let group = find(&tree, |n| n.key == group_key).expect("choice group node");
        assert_eq!(group.role, AccessRole::ChoiceRadioGroup);
        assert_eq!(
            dom_element_id(&prompt_key).as_deref(),
            Some(expected_prompt_id.as_str())
        );
        assert_eq!(
            group.labelled_by.as_deref(),
            Some(expected_prompt_id.as_str())
        );
        assert!(!group.is_disabled_input());
        assert!(is_container_role(group.role));
        assert!(!is_container_role(AccessRole::RadioGroup));
        assert_eq!(dom_parent_key(&tree, group), None);

        let choices: Vec<_> = tree
            .nodes
            .iter()
            .filter(|n| matches!(n.target, Some(FocusTarget::Choice(_))))
            .collect();
        assert_eq!(choices.len(), 2);
        for choice in choices {
            assert_eq!(choice.role, AccessRole::Radio);
            assert_eq!(choice.parent.as_deref(), Some(group_key.as_str()));
            assert_eq!(
                choice.radio_group.as_deref(),
                Some(format!("choice:{slide_id}").as_str())
            );
        }
    }
}

#[test]
fn m67_s4_mr_choices_nest_in_group_without_radio_name_and_standalone_checkbox_stays_outside() {
    let text = json!({
        "schema_version": 1,
        "id": "access-test-mr",
        "title": "Access Test",
        "variables": [{ "name": "agree", "value": false }],
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "mr1",
                "title": "MR",
                "objects": [{
                    "id": "cb1",
                    "kind": { "type": "checkbox", "variable": "agree", "label": "I agree" },
                    "frame": { "x": 20.0, "y": 400.0, "w": 200.0, "h": 40.0 }
                }],
                "question": {
                    "kind": "multiple_response",
                    "prompt": "Pick all",
                    "choices": [
                        { "id": "a", "text": "One", "correct": true },
                        { "id": "b", "text": "Two", "correct": false }
                    ]
                }
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&text).expect("valid course");
    let p = player(&c);
    let tree = tree_for(&p, false, false);

    let group = find(&tree, |n| n.key == "choice-group:mr1").expect("mr group");
    assert_eq!(group.role, AccessRole::Group);
    assert_eq!(group.labelled_by.as_deref(), Some("cc-prompt-mr1"));
    assert!(!group.is_disabled_input());
    assert!(is_container_role(group.role));

    let choices: Vec<_> = tree
        .nodes
        .iter()
        .filter(|n| matches!(n.target, Some(FocusTarget::Choice(_))))
        .collect();
    assert_eq!(choices.len(), 2);
    for choice in choices {
        assert_eq!(choice.role, AccessRole::Checkbox);
        assert_eq!(choice.parent.as_deref(), Some("choice-group:mr1"));
        assert_eq!(choice.radio_group, None);
    }

    let standalone = find(&tree, |n| {
        n.target == Some(FocusTarget::Object("cb1".into()))
    })
    .expect("standalone checkbox");
    assert_eq!(standalone.role, AccessRole::Checkbox);
    assert_eq!(standalone.parent, None);
}

#[test]
fn m67_s4_dom_parent_key_resolves_groups_tables_and_lightbox_dialogs() {
    let c = course(json!([
        {
            "id": "s1",
            "title": "Main",
            "objects": [{
                "id": "open_lb",
                "kind": { "type": "button", "label": "Open" },
                "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 40.0 }
            }],
            "triggers": [{
                "action": { "action": "lightbox_slide", "slide": "lb" },
                "when": { "event": "click", "object": "open_lb" }
            }]
        },
        {
            "id": "lb",
            "title": "Lightbox",
            "objects": [
                table_object("tbl"),
                button_object("extra", "Extra")
            ],
            "question": {
                "kind": "multiple_choice",
                "prompt": "Inside lightbox",
                "choices": [
                    { "id": "a", "text": "Yes", "correct": true },
                    { "id": "b", "text": "No", "correct": false }
                ]
            }
        }
    ]));
    let mut p = player(&c);
    p.handle(&Input::Click {
        object: "open_lb".into(),
    });
    let tree = tree_for(&p, false, false);

    let dialog = find(&tree, |n| n.role == AccessRole::Dialog).expect("dialog");
    assert_eq!(dom_parent_key(&tree, dialog), None);

    let table = find(&tree, |n| n.role == AccessRole::Table).expect("table");
    assert_eq!(dom_parent_key(&tree, table), Some(dialog.key.as_str()));

    let row = find(&tree, |n| n.role == AccessRole::Row).expect("row");
    assert_eq!(dom_parent_key(&tree, row), Some(table.key.as_str()));

    let header = find(&tree, |n| n.role == AccessRole::ColumnHeader).expect("header");
    assert_eq!(dom_parent_key(&tree, header), Some(row.key.as_str()));

    let group = find(&tree, |n| n.key == "choice-group:lb").expect("choice group");
    assert_eq!(dom_parent_key(&tree, group), Some(dialog.key.as_str()));

    let choice = find(&tree, |n| matches!(n.target, Some(FocusTarget::Choice(_)))).expect("choice");
    assert_eq!(dom_parent_key(&tree, choice), Some("choice-group:lb"));

    let extra = find(&tree, |n| {
        n.target == Some(FocusTarget::Object("extra".into()))
    })
    .expect("extra button");
    assert_eq!(dom_parent_key(&tree, extra), Some(dialog.key.as_str()));
}

#[test]
fn m67_s4_dom_key_action_ignores_arrows_on_radio_so_slides_do_not_jump() {
    use egui::Key;
    let target = FocusTarget::Choice("a".into());
    for key in [
        Key::ArrowLeft,
        Key::ArrowRight,
        Key::ArrowUp,
        Key::ArrowDown,
    ] {
        assert_eq!(
            dom_key_action(
                AccessRole::Radio,
                "choice:s1:a",
                &target,
                key,
                false,
                false,
                false
            ),
            DomKeyAction::Ignore,
            "expected Ignore for {key:?} on Radio"
        );
    }
    assert_eq!(
        dom_key_action(
            AccessRole::Radio,
            "choice:s1:a",
            &target,
            Key::Escape,
            false,
            false,
            false
        ),
        DomKeyAction::Forward
    );
}

#[test]
fn m100_s15b_access_tree_has_one_heading_for_question_title() {
    let c = course(
        json!([{"id":"q1","title":"Pick one","question":{"kind":"multiple_choice","prompt":"Pick  one","choices":[{"id":"a","text":"A","correct":true},{"id":"b","text":"B"}]},"triggers":[{"action":{"action":"submit_question"},"when":{"event":"submit"}}]}]),
    );
    let tree = tree_for(&player(&c), false, false);
    assert_eq!(
        tree.nodes
            .iter()
            .filter(|n| n.role == AccessRole::Heading)
            .count(),
        1
    );
    let prompt = find(&tree, |n| n.key == "prompt:q1").unwrap();
    assert_eq!(prompt.role, AccessRole::Heading);
    assert_eq!(
        tree.nodes.iter().filter(|n| n.key == "prompt:q1").count(),
        1
    );
    let group = find(&tree, |n| n.key == "choice-group:q1").unwrap();
    assert_eq!(group.labelled_by, dom_element_id(&prompt.key));
}

#[test]
fn m67_s4_dom_element_id_sanitizes_prompt_keys_and_locked_question_omits_empty_group() {
    assert_eq!(
        dom_element_id("prompt:slide 1/a:b").as_deref(),
        Some("cc-prompt-slide-1-a-b")
    );
    assert_eq!(dom_element_id("heading:slide1"), None);
    assert_eq!(dom_element_id("choice:slide1:a"), None);

    let c = course(json!([{
        "id": "q1",
        "title": "Locked",
        "question": {
            "kind": "multiple_choice",
            "prompt": "Pick one",
            "attempts": 1,
            "choices": [
                { "id": "a", "text": "Alpha", "correct": true },
                { "id": "b", "text": "Beta", "correct": false }
            ]
        },
        "triggers": [{
            "action": { "action": "submit_question" },
            "when": { "event": "submit" }
        }]
    }]));
    let mut p = player(&c);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&Input::Submit);
    assert!(p.question_locked());
    let tree = tree_for(&p, false, false);
    assert!(
        find(&tree, |n| n.key == "choice-group:q1").is_none(),
        "locked question with no choices must not emit an empty choice group"
    );
}

#[test]
fn m67_s5_hotspot_access_tree_labelled_vs_unlabelled_and_review_marks() {
    // 1) Unlabelled hotspot keeps AccessRole::Slider.
    let unlabelled = course(json!([{
        "id": "s1",
        "title": "Unlabelled",
        "objects": [{
            "id": "img",
            "kind": { "type": "image", "src": "a.png", "alt": "Diagram" },
            "frame": { "x": 0.0, "y": 0.0, "w": 300.0, "h": 200.0 }
        }],
        "question": {
            "kind": "hotspot",
            "prompt": "Place it",
            "choices": [],
            "hotspot_image": "img",
            "regions": [{ "id": "r1", "shape": "rect", "x": 10.0, "y": 10.0, "w": 50.0, "h": 50.0, "correct": true }]
        }
    }]));
    let p = player(&unlabelled);
    let tree = tree_for(&p, false, false);
    assert!(
        find(&tree, |n| n.key == "hotspot:s1"
            && n.role == AccessRole::Slider)
        .is_some()
    );
    assert!(find(&tree, |n| n.key == "choice-group:s1").is_none());

    // 2) Labelled markers == 1 emits ChoiceRadioGroup + Radio with radio_group, reflecting mouse markers.
    let single = course(json!([{
        "id": "s1",
        "title": "Single",
        "objects": [{
            "id": "img",
            "kind": { "type": "image", "src": "a.png", "alt": "Diagram" },
            "frame": { "x": 0.0, "y": 0.0, "w": 300.0, "h": 200.0 }
        }],
        "question": {
            "kind": "hotspot",
            "prompt": "Pick one",
            "choices": [],
            "hotspot_image": "img",
            "markers": 1,
            "regions": [
                { "id": "r1", "shape": "rect", "x": 10.0, "y": 10.0, "w": 50.0, "h": 50.0, "correct": true, "label": "First" },
                { "id": "r2", "shape": "rect", "x": 100.0, "y": 10.0, "w": 50.0, "h": 50.0, "correct": false, "label": "Second" }
            ]
        }
    }]));
    let mut p = player(&single);
    p.handle(&Input::HotspotClicked { x: 25.0, y: 25.0 });
    let tree = tree_for(&p, false, false);
    assert!(find(&tree, |n| n.key == "hotspot:s1").is_none());
    let group = find(&tree, |n| n.key == "choice-group:s1").expect("choice-group");
    assert_eq!(group.role, AccessRole::ChoiceRadioGroup);
    assert_eq!(group.labelled_by, dom_element_id("prompt:s1"));
    let r1 = find(&tree, |n| n.key == "hotspot-choice:s1:r1").expect("r1");
    assert_eq!(r1.role, AccessRole::Radio);
    assert_eq!(r1.checked, Some(true));
    assert_eq!(r1.radio_group.as_deref(), Some("choice:s1"));
    assert_eq!(r1.parent.as_deref(), Some("choice-group:s1"));
    let r2 = find(&tree, |n| n.key == "hotspot-choice:s1:r2").expect("r2");
    assert_eq!(r2.role, AccessRole::Radio);
    assert_eq!(r2.checked, Some(false));

    // 3) Labelled markers > 1 emits Group + Checkbox, and review mode sets markCorrect/markIncorrect/markMissed.
    let multi = course(json!([{
        "id": "s1",
        "title": "Multi",
        "objects": [
            {
                "id": "img",
                "kind": { "type": "image", "src": "a.png", "alt": "Diagram" },
                "frame": { "x": 0.0, "y": 0.0, "w": 400.0, "h": 200.0 }
            },
            {
                "id": "btn-review",
                "kind": { "type": "button", "label": "Review" },
                "frame": { "x": 0.0, "y": 220.0, "w": 100.0, "h": 40.0 }
            }
        ],
        "question": {
            "kind": "hotspot",
            "prompt": "Pick two",
            "choices": [],
            "hotspot_image": "img",
            "markers": 2,
            "attempts": 1,
            "regions": [
                { "id": "hit_correct", "shape": "rect", "x": 10.0, "y": 10.0, "w": 50.0, "h": 50.0, "correct": true, "label": "Hit" },
                { "id": "hit_wrong", "shape": "rect", "x": 100.0, "y": 10.0, "w": 50.0, "h": 50.0, "correct": false, "label": "Wrong" },
                { "id": "missed", "shape": "rect", "x": 200.0, "y": 10.0, "w": 50.0, "h": 50.0, "correct": true, "label": "Missed" }
            ]
        },
        "triggers": [
            { "action": { "action": "submit_question" }, "when": { "event": "submit" } },
            { "action": { "action": "review_quiz" }, "when": { "event": "click", "object": "btn-review" } }
        ]
    },
    {
        "id": "s2",
        "title": "Unanswered Hotspot",
        "objects": [{
            "id": "img2",
            "kind": { "type": "image", "src": "a.png", "alt": "Diagram" },
            "frame": { "x": 0.0, "y": 0.0, "w": 400.0, "h": 200.0 }
        }],
        "question": {
            "kind": "hotspot",
            "prompt": "Pick one",
            "choices": [],
            "hotspot_image": "img2",
            "markers": 1,
            "regions": [
                { "id": "r1", "shape": "rect", "x": 10.0, "y": 10.0, "w": 50.0, "h": 50.0, "correct": true, "label": "Secret" }
            ]
        }
    }]));
    let mut p = player(&multi);
    p.handle(&Input::HotspotClicked { x: 25.0, y: 25.0 });
    p.handle(&Input::HotspotClicked { x: 125.0, y: 25.0 });
    let tree = tree_for(&p, false, false);
    let group = find(&tree, |n| n.key == "choice-group:s1").expect("choice-group");
    assert_eq!(group.role, AccessRole::Group);
    let hit_correct =
        find(&tree, |n| n.key == "hotspot-choice:s1:hit_correct").expect("hit_correct");
    assert_eq!(hit_correct.role, AccessRole::Checkbox);
    assert_eq!(hit_correct.radio_group, None);
    assert_eq!(hit_correct.checked, Some(true));

    p.handle(&Input::Submit);
    p.handle(&Input::Click {
        object: "btn-review".into(),
    });
    assert!(p.is_reviewing());
    let tree = tree_for(&p, false, false);
    assert_eq!(
        find(&tree, |n| n.key == "hotspot-choice:s1:hit_correct").and_then(|n| n.value.as_deref()),
        Some(p.course().chrome_string("markCorrect"))
    );
    assert_eq!(
        find(&tree, |n| n.key == "hotspot-choice:s1:hit_wrong").and_then(|n| n.value.as_deref()),
        Some(p.course().chrome_string("markIncorrect"))
    );
    assert_eq!(
        find(&tree, |n| n.key == "hotspot-choice:s1:missed").and_then(|n| n.value.as_deref()),
        Some(p.course().chrome_string("markMissed"))
    );

    // Jumping to an unanswered hotspot while reviewing must not leak markMissed.
    p.handle(&Input::GoTo { slide: "s2".into() });
    assert!(p.is_reviewing());
    let unanswered_tree = tree_for(&p, false, false);
    assert_eq!(
        find(&unanswered_tree, |n| n.key == "hotspot-choice:s2:r1")
            .and_then(|n| n.value.as_deref()),
        None
    );
}

#[test]
fn m67_s6_drag_drop_announces_dropped_on_target_for_question_and_free_drag() {
    use crate::compose::compose;
    use crate::player_frame::PlayerFrame;

    let send_key = |ctx: &egui::Context,
                    frame: &mut PlayerFrame,
                    p: &Player<'_>,
                    key: egui::Key|
     -> Vec<Input> {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(800.0, 450.0),
            )),
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut inputs = Vec::new();
        let mut drawer = false;
        let full = ctx.run_ui(raw, |ui| {
            inputs = frame
                .focus_mut()
                .update(ui, p, false, false, &mut drawer, None);
        });
        full.drop_without_applying_deltas();
        inputs
    };

    // 1. Drag-and-drop question item
    let q_course = course(json!([{
        "id": "s1",
        "title": "Drag Q",
        "objects": [
            { "id": "d1", "kind": { "type": "text", "text": "Apple" }, "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 } },
            { "id": "t1", "kind": { "type": "text", "text": "Basket" }, "frame": { "x": 100.0, "y": 0.0, "w": 60.0, "h": 60.0 } },
            { "id": "t2", "kind": { "type": "text", "text": "Bowl" }, "frame": { "x": 200.0, "y": 0.0, "w": 60.0, "h": 60.0 } }
        ],
        "question": {
            "kind": "drag_drop",
            "prompt": "Drag",
            "choices": [],
            "drag_items": [{ "item": "d1", "target": "t1" }],
            "drop_targets": ["t1", "t2"]
        }
    }]));
    let mut p = player(&q_course);
    let ctx = egui::Context::default();
    let mut frame = PlayerFrame::new();
    let _ = send_key(&ctx, &mut frame, &p, egui::Key::Tab);
    let idle = build_access_tree(&p, &frame, &compose(&p), false, false);

    // Pick up via Space (starts over first target, Basket)
    let _ = send_key(&ctx, &mut frame, &p, egui::Key::Space);
    let picked = build_access_tree(&p, &frame, &compose(&p), false, false);
    assert_eq!(
        announcement(Some(&idle), &picked, &p).as_deref(),
        Some("Picked up Apple")
    );

    // Cycle to next target via ArrowRight -> Bowl
    let _ = send_key(&ctx, &mut frame, &p, egui::Key::ArrowRight);
    let over = build_access_tree(&p, &frame, &compose(&p), false, false);
    assert_eq!(
        announcement(Some(&picked), &over, &p).as_deref(),
        Some("Apple over Bowl")
    );

    // Drop via Space -> runtime handles DragDropped, focus clears drag, same-frame tree announces drop
    let drop_inputs = send_key(&ctx, &mut frame, &p, egui::Key::Space);
    for input in &drop_inputs {
        p.handle(input);
    }
    frame.sync_focus(&p, false, false);
    let dropped = build_access_tree(&p, &frame, &compose(&p), false, false);
    assert_eq!(
        announcement(Some(&over), &dropped, &p).as_deref(),
        Some("Apple dropped on Bowl")
    );

    // 2. Free-drag object
    let free_course = course(json!([{
        "id": "s1",
        "title": "Free Drag",
        "objects": [
            {
                "id": "box1",
                "kind": { "type": "text", "text": "Box" },
                "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 },
                "drag": { "targets": ["zone1", "zone2"] }
            },
            {
                "id": "zone1",
                "kind": { "type": "text", "text": "Zone" },
                "frame": { "x": 120.0, "y": 0.0, "w": 60.0, "h": 60.0 }
            },
            {
                "id": "zone2",
                "kind": { "type": "text", "text": "Bin" },
                "frame": { "x": 220.0, "y": 0.0, "w": 60.0, "h": 60.0 }
            }
        ]
    }]));
    let mut fp = player(&free_course);
    let fctx = egui::Context::default();
    let mut fframe = PlayerFrame::new();
    let _ = send_key(&fctx, &mut fframe, &fp, egui::Key::Tab);
    let f_idle = build_access_tree(&fp, &fframe, &compose(&fp), false, false);

    let _ = send_key(&fctx, &mut fframe, &fp, egui::Key::Space);
    let f_picked = build_access_tree(&fp, &fframe, &compose(&fp), false, false);
    assert_eq!(
        announcement(Some(&f_idle), &f_picked, &fp).as_deref(),
        Some("Picked up Box")
    );

    let _ = send_key(&fctx, &mut fframe, &fp, egui::Key::ArrowRight);
    let f_over = build_access_tree(&fp, &fframe, &compose(&fp), false, false);
    assert_eq!(
        announcement(Some(&f_picked), &f_over, &fp).as_deref(),
        Some("Box over Bin")
    );

    let f_drop_inputs = send_key(&fctx, &mut fframe, &fp, egui::Key::Space);
    for input in &f_drop_inputs {
        fp.handle(input);
    }
    fframe.sync_focus(&fp, false, false);
    let f_dropped = build_access_tree(&fp, &fframe, &compose(&fp), false, false);
    assert_eq!(
        announcement(Some(&f_over), &f_dropped, &fp).as_deref(),
        Some("Box dropped on Bin")
    );
}

#[test]
fn m67_s6_returned_item_announcement_on_wrong_target_and_return_on_miss_but_not_escape() {
    use super::returned_item_announcement;

    // 1. DragDrop question with return_if_wrong: true
    let q_course = course(json!([{
        "id": "s1",
        "title": "Drag Q",
        "objects": [
            { "id": "d1", "kind": { "type": "text", "text": "D1" }, "frame": { "x": 10.0, "y": 10.0, "w": 40.0, "h": 40.0 } },
            { "id": "right", "kind": { "type": "text", "text": "Right" }, "frame": { "x": 100.0, "y": 10.0, "w": 60.0, "h": 60.0 } },
            { "id": "wrong", "kind": { "type": "text", "text": "Wrong" }, "frame": { "x": 200.0, "y": 10.0, "w": 60.0, "h": 60.0 } }
        ],
        "question": {
            "kind": "drag_drop",
            "prompt": "Drag",
            "choices": [],
            "drag_items": [{ "item": "d1", "target": "right" }],
            "drop_targets": ["right", "wrong"],
            "return_if_wrong": true
        }
    }]));
    let mut p = player(&q_course);
    // (a) Dropped on wrong target -> snaps back -> "D1 went back"
    let wrong_input = Input::DragDropped {
        item: "d1".into(),
        target: Some("wrong".into()),
        x: 200.0,
        y: 10.0,
    };
    let wrong_effects = p.handle(&wrong_input);
    assert_eq!(
        returned_item_announcement(&p, &wrong_input, &wrong_effects).as_deref(),
        Some("D1 went back")
    );

    // (b) Drop home (target: None, e.g. deliberate return or Escape) -> None
    let home_input = Input::DragDropped {
        item: "d1".into(),
        target: None,
        x: 10.0,
        y: 10.0,
    };
    let home_effects = p.handle(&home_input);
    assert_eq!(
        returned_item_announcement(&p, &home_input, &home_effects),
        None
    );

    // 2. Free-drag object with return_on_miss: true
    let free_course = course(json!([{
        "id": "s1",
        "title": "Free Drag",
        "objects": [
            {
                "id": "box1",
                "kind": { "type": "text", "text": "Box" },
                "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 },
                "drag": { "targets": ["zone1"], "return_on_miss": true }
            },
            {
                "id": "zone1",
                "kind": { "type": "text", "text": "Zone" },
                "frame": { "x": 100.0, "y": 100.0, "w": 60.0, "h": 60.0 }
            }
        ]
    }]));
    let mut fp = player(&free_course);
    // (c) Misses all targets -> snaps back -> "Box went back"
    let miss_input = Input::ObjectDropped {
        object: "box1".into(),
        x: 400.0,
        y: 400.0,
    };
    let miss_effects = fp.handle(&miss_input);
    assert_eq!(
        returned_item_announcement(&fp, &miss_input, &miss_effects).as_deref(),
        Some("Box went back")
    );

    // (d) Lands on zone1 -> None
    let hit_input = Input::ObjectDropped {
        object: "box1".into(),
        x: 110.0,
        y: 110.0,
    };
    let hit_effects = fp.handle(&hit_input);
    assert_eq!(
        returned_item_announcement(&fp, &hit_input, &hit_effects),
        None
    );
}

#[test]
fn m100_s15d_submit_announces_result_once_and_restores_focus() {
    use coursecraft_course::{QuestionKind, scaffold};
    for (choice, attempts, expected) in [
        ("a", 1, "Correct. That's the right answer."),
        ("b", 1, "Incorrect. That isn't the right answer."),
        ("b", 2, "Incorrect. Try again. Have another go."),
    ] {
        let mut c = course(json!([]));
        let mut slide = scaffold::question_slide(
            &c.theme,
            c.slide_size,
            "s".into(),
            QuestionKind::MultipleChoice,
            "Quiz".into(),
            &|q| q.attempts = attempts,
        )
        .unwrap();
        scaffold::add_try_again_layer(&mut slide, &c.theme, c.slide_size);
        c.scenes[0].slides.push(slide);
        let mut p = player(&c);
        let before = tree_for(&p, false, false);
        p.handle(&Input::SelectChoice {
            choice: choice.into(),
        });
        p.handle(&Input::Click {
            object: "button1".into(),
        });
        let after = tree_for(&p, false, false);
        assert_eq!(
            announcement(Some(&before), &after, &p).as_deref(),
            Some(expected)
        );
        let button = p.active_dialog_layer().unwrap().objects[4].id.clone();
        assert_eq!(targets(&after), [FocusTarget::Object(button.clone())]);
        p.handle(&Input::Click { object: button });
        assert!(
            targets(&tree_for(&p, false, false)).contains(&FocusTarget::Object("button1".into()))
        );
    }
}

#[test]
fn m67_s6_submit_result_announces_correct_incorrect_try_again_and_merges_layer() {
    let submit_trigger = json!([{
        "action": { "action": "submit_question" },
        "when": { "event": "submit" }
    }]);

    // 1. Correct, no feedback layer -> "Correct"
    let c_no_layer = course(json!([{
        "id": "s1",
        "title": "MC",
        "question": {
            "kind": "multiple_choice",
            "prompt": "Pick A",
            "choices": [
                { "id": "a", "text": "A", "correct": true },
                { "id": "b", "text": "B", "correct": false }
            ],
            "attempts": 1
        },
        "triggers": submit_trigger
    }]));
    let mut p = player(&c_no_layer);
    let before = tree_for(&p, false, false);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&Input::Submit);
    let after = tree_for(&p, false, false);
    assert_eq!(
        announcement(Some(&before), &after, &p).as_deref(),
        Some("Correct")
    );

    // 2. Correct, feedback layer already starting with "Correct!" -> no duplicate prefix
    let c_with_prefix_layer = course(json!([{
        "id": "s1",
        "title": "MC",
        "layers": [{
            "id": "correct",
            "name": "Correct",
            "objects": [{ "id": "msg", "kind": { "type": "text", "text": "Correct! Nice work." }, "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 40.0 } }]
        }],
        "question": {
            "kind": "multiple_choice",
            "prompt": "Pick A",
            "choices": [
                { "id": "a", "text": "A", "correct": true },
                { "id": "b", "text": "B", "correct": false }
            ],
            "attempts": 1,
            "correct_layer": "correct"
        },
        "triggers": submit_trigger
    }]));
    let mut p = player(&c_with_prefix_layer);
    let before = tree_for(&p, false, false);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&Input::Submit);
    let after = tree_for(&p, false, false);
    assert_eq!(
        announcement(Some(&before), &after, &p).as_deref(),
        Some("Correct! Nice work.")
    );

    // 3. Try Again: empty layer (only Retry button) -> "Incorrect. Try again."
    let c_try_empty = course(json!([{
        "id": "s1",
        "title": "MC",
        "layers": [{
            "id": "try_again",
            "name": "Try Again",
            "objects": [{ "id": "retry", "kind": { "type": "button", "label": "Retry" }, "frame": { "x": 0.0, "y": 0.0, "w": 80.0, "h": 30.0 } }]
        }],
        "question": {
            "kind": "multiple_choice",
            "prompt": "Pick A",
            "choices": [
                { "id": "a", "text": "A", "correct": true },
                { "id": "b", "text": "B", "correct": false }
            ],
            "attempts": 2,
            "try_again_layer": "try_again"
        },
        "triggers": submit_trigger
    }]));
    let mut p = player(&c_try_empty);
    let before = tree_for(&p, false, false);
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&Input::Submit);
    let after = tree_for(&p, false, false);
    assert_eq!(
        announcement(Some(&before), &after, &p).as_deref(),
        Some("Incorrect. Try again.")
    );

    // 4. Try Again with hint text -> "Incorrect. Try again. Check the manual."
    let c_try_hint = course(json!([{
        "id": "s1",
        "title": "MC",
        "layers": [{
            "id": "try_again",
            "name": "Try Again",
            "objects": [{ "id": "hint", "kind": { "type": "text", "text": "Check the manual." }, "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 30.0 } }]
        }],
        "question": {
            "kind": "multiple_choice",
            "prompt": "Pick A",
            "choices": [
                { "id": "a", "text": "A", "correct": true },
                { "id": "b", "text": "B", "correct": false }
            ],
            "attempts": 2,
            "try_again_layer": "try_again"
        },
        "triggers": submit_trigger
    }]));
    let mut p = player(&c_try_hint);
    let before = tree_for(&p, false, false);
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&Input::Submit);
    let after = tree_for(&p, false, false);
    assert_eq!(
        announcement(Some(&before), &after, &p).as_deref(),
        Some("Incorrect. Try again. Check the manual.")
    );

    // 5. Final Incorrect (attempts: 1) -> "Incorrect"
    let c_incorrect = course(json!([{
        "id": "s1",
        "title": "MC",
        "question": {
            "kind": "multiple_choice",
            "prompt": "Pick A",
            "choices": [
                { "id": "a", "text": "A", "correct": true },
                { "id": "b", "text": "B", "correct": false }
            ],
            "attempts": 1
        },
        "triggers": submit_trigger
    }]));
    let mut p = player(&c_incorrect);
    let before = tree_for(&p, false, false);
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&Input::Submit);
    let after = tree_for(&p, false, false);
    assert_eq!(
        announcement(Some(&before), &after, &p).as_deref(),
        Some("Incorrect")
    );

    // 6. Survey question (essay) -> no extra result prefix
    let c_survey = course(json!([{
        "id": "s1",
        "title": "Survey",
        "layers": [{
            "id": "thanks",
            "name": "Thanks",
            "objects": [{ "id": "msg", "kind": { "type": "text", "text": "Thanks for sharing." }, "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 30.0 } }]
        }],
        "question": {
            "kind": "essay",
            "prompt": "Tell us more",
            "choices": [],
            "correct_layer": "thanks"
        },
        "triggers": submit_trigger
    }]));
    let mut p = player(&c_survey);
    let before = tree_for(&p, false, false);
    p.handle(&Input::TextEntered {
        text: "Great".into(),
    });
    p.handle(&Input::Submit);
    let after = tree_for(&p, false, false);
    assert_eq!(
        announcement(Some(&before), &after, &p).as_deref(),
        Some("Thanks for sharing.")
    );
}

#[test]
fn m67_s6_drawer_close_does_not_reannounce_result_and_prefix_checks_word_boundary() {
    let submit_trigger = json!([{
        "action": { "action": "submit_question" },
        "when": { "event": "submit" }
    }]);

    // 1. Opening and closing the outline drawer on an already-answered question
    //    slide must not re-announce the question result.
    let c_answered = course(json!([{
        "id": "s1",
        "title": "MC",
        "question": {
            "kind": "multiple_choice",
            "prompt": "Pick A",
            "choices": [
                { "id": "a", "text": "A", "correct": true },
                { "id": "b", "text": "B", "correct": false }
            ],
            "attempts": 1
        },
        "triggers": submit_trigger
    }]));
    let mut p = player(&c_answered);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&Input::Submit);
    let mut drawer_frame = PlayerFrame::new();
    drawer_frame.open_drawer();
    drawer_frame.focus_mut().rebuild(&p, true, true, true);
    let with_drawer = build_access_tree(&p, &drawer_frame, &compose(&p), true, true);
    let after_close = tree_for(&p, true, true);
    assert_eq!(announcement(Some(&with_drawer), &after_close, &p), None);

    // 2. Layer text starting with a longer word like "Correction:" must keep
    //    the "Correct." result prefix rather than treating it as a duplicate.
    let c_word_boundary = course(json!([{
        "id": "s1",
        "title": "MC",
        "layers": [{
            "id": "correct",
            "name": "Correct",
            "objects": [{ "id": "msg", "kind": { "type": "text", "text": "Correction: the limit is 10." }, "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 30.0 } }]
        }],
        "question": {
            "kind": "multiple_choice",
            "prompt": "Pick A",
            "choices": [
                { "id": "a", "text": "A", "correct": true },
                { "id": "b", "text": "B", "correct": false }
            ],
            "attempts": 1,
            "correct_layer": "correct"
        },
        "triggers": submit_trigger
    }]));
    let mut p = player(&c_word_boundary);
    let before = tree_for(&p, false, false);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&Input::Submit);
    let after = tree_for(&p, false, false);
    assert_eq!(
        announcement(Some(&before), &after, &p).as_deref(),
        Some("Correct. Correction: the limit is 10.")
    );
}

#[test]
fn m67_s7_video_and_audio_content_nodes_use_description_and_skip_undescribed_audio() {
    let c = course(json!([{
        "id": "s1",
        "title": "Media",
        "objects": [
            {
                "id": "vid_described_id",
                "description": "Safety walkthrough",
                "kind": { "type": "video", "src": "secret_filename.mp4" },
                "frame": { "x": 10.0, "y": 10.0, "w": 200.0, "h": 120.0 }
            },
            {
                "id": "vid_bare_id",
                "kind": { "type": "video", "src": "bare_clip.mp4" },
                "frame": { "x": 10.0, "y": 140.0, "w": 200.0, "h": 120.0 }
            },
            {
                "id": "vid_click_id",
                "kind": { "type": "video", "src": "click_clip.mp4" },
                "frame": { "x": 10.0, "y": 270.0, "w": 200.0, "h": 120.0 }
            },
            {
                "id": "aud_described_id",
                "description": "Host welcome narration",
                "kind": { "type": "audio", "src": "welcome.mp3" },
                "frame": { "x": 220.0, "y": 10.0, "w": 40.0, "h": 40.0 }
            },
            {
                "id": "aud_bare_id",
                "kind": { "type": "audio", "src": "bg_music.mp3" },
                "frame": { "x": 220.0, "y": 60.0, "w": 40.0, "h": 40.0 }
            }
        ],
        "triggers": [{
            "when": { "event": "click", "object": "vid_click_id" },
            "action": { "action": "play_media", "object": "vid_click_id" }
        }]
    }]));
    let p = player(&c);
    let tree = tree_for(&p, false, false);

    let vid_desc = tree
        .nodes
        .iter()
        .find(|n| n.key == "object:s1:vid_described_id")
        .expect("described video node");
    assert_eq!(vid_desc.role, AccessRole::Button);
    assert_eq!(vid_desc.label, "Safety walkthrough");

    let vid_bare = tree
        .nodes
        .iter()
        .find(|n| n.key == "object:s1:vid_bare_id")
        .expect("bare video node");
    assert_eq!(vid_bare.role, AccessRole::Button);
    assert_eq!(vid_bare.label, "Video");

    let vid_click = tree
        .nodes
        .iter()
        .find(|n| n.key == "object:s1:vid_click_id")
        .expect("clickable video node");
    assert_eq!(vid_click.role, AccessRole::Button);
    assert_eq!(vid_click.label, "Video");

    let aud_desc = tree
        .nodes
        .iter()
        .find(|n| n.key == "object:s1:aud_described_id")
        .expect("described audio node");
    assert_eq!(aud_desc.role, AccessRole::Text);
    assert_eq!(aud_desc.label, "Host welcome narration");

    assert!(
        !tree
            .nodes
            .iter()
            .any(|n| n.key.contains("aud_bare_id") || n.label == "Audio"),
        "undescribed background audio should be omitted"
    );
    for node in &tree.nodes {
        assert!(!node.label.contains("_id"), "leaked id in {}", node.label);
        assert!(
            !node.label.contains(".mp4") && !node.label.contains(".mp3"),
            "leaked filename in {}",
            node.label
        );
    }
}

#[test]
fn m67_s7_no_internal_id_leaks_on_clickable_objects_drag_items_or_groups() {
    let mut c = course(json!([{
        "id": "s1",
        "title": "Fallbacks",
        "objects": [
            {
                "id": "click_shape_id",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#ffffff" },
                "frame": { "x": 10.0, "y": 10.0, "w": 80.0, "h": 40.0 }
            },
            {
                "id": "drag_shape_id",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#ffffff" },
                "frame": { "x": 10.0, "y": 60.0, "w": 80.0, "h": 40.0 }
            },
            {
                "id": "drop_target_id",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#ffffff" },
                "frame": { "x": 200.0, "y": 60.0, "w": 100.0, "h": 80.0 }
            },
            {
                "id": "group_member_id",
                "group": "grp_unnamed_id",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#ffffff" },
                "frame": { "x": 10.0, "y": 120.0, "w": 80.0, "h": 40.0 }
            }
        ],
        "groups": [{
            "id": "grp_unnamed_id",
            "interactive": true
        }],
        "question": {
            "kind": "drag_drop",
            "prompt": "Drag it",
            "choices": [],
            "drag_items": [{ "item": "drag_shape_id", "target": "drop_target_id" }],
            "drop_targets": ["drop_target_id"]
        },
        "triggers": [{
            "when": { "event": "click", "object": "click_shape_id" },
            "action": { "action": "jump_to_slide", "target": "next" }
        }]
    }]));

    let p = player(&c);
    let tree = tree_for(&p, false, false);
    assert_eq!(
        tree.nodes
            .iter()
            .find(|n| n.key == "object:s1:click_shape_id")
            .expect("clickable shape")
            .label,
        "Shape"
    );
    assert_eq!(
        tree.nodes
            .iter()
            .find(|n| n.key == "drag:s1:drag_shape_id")
            .expect("drag item")
            .label,
        "Shape"
    );
    assert_eq!(
        tree.nodes
            .iter()
            .find(|n| n.key == "group:s1:grp_unnamed_id")
            .expect("interactive group")
            .label,
        "Button"
    );

    c.strings.insert("shape".to_owned(), "Forme".to_owned());
    c.strings.insert("button".to_owned(), "Bouton".to_owned());
    let p_fr = player(&c);
    let tree_fr = tree_for(&p_fr, false, false);
    assert_eq!(
        tree_fr
            .nodes
            .iter()
            .find(|n| n.key == "object:s1:click_shape_id")
            .expect("clickable shape fr")
            .label,
        "Forme"
    );
    assert_eq!(
        tree_fr
            .nodes
            .iter()
            .find(|n| n.key == "drag:s1:drag_shape_id")
            .expect("drag item fr")
            .label,
        "Forme"
    );
    assert_eq!(
        tree_fr
            .nodes
            .iter()
            .find(|n| n.key == "group:s1:grp_unnamed_id")
            .expect("interactive group fr")
            .label,
        "Bouton"
    );
}

#[test]
fn m67_s7_audio_respects_timing_and_non_interactive_video_uses_content_node() {
    let c = Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "media-timing",
            "title": "Media Timing",
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Media slide",
                    "duration_ms": 10000,
                    "objects": [
                        {
                            "id": "vid_disabled_desc",
                            "initial_state": "disabled",
                            "states": [{ "name": "disabled" }],
                            "description": "Archived clip",
                            "kind": { "type": "video", "src": "archived.mp4" },
                            "frame": { "x": 10.0, "y": 120.0, "w": 160.0, "h": 90.0 }
                        },
                        {
                            "id": "vid_disabled_bare",
                            "initial_state": "disabled",
                            "states": [{ "name": "disabled" }],
                            "kind": { "type": "video", "src": "disabled_bare.mp4" },
                            "frame": { "x": 180.0, "y": 120.0, "w": 160.0, "h": 90.0 }
                        },
                        {
                            "id": "aud_delayed",
                            "description": "Late narration cue",
                            "timing": { "start_ms": 5000, "end_ms": 8000 },
                            "kind": { "type": "audio", "src": "late.mp3" },
                            "frame": { "x": 10.0, "y": 220.0, "w": 40.0, "h": 40.0 }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut p = player(&c);
    let tree_t0 = tree_for(&p, false, false);

    // Non-interactive (disabled) videos go through content_node as AccessRole::Image.
    let vid_dis_desc = tree_t0
        .nodes
        .iter()
        .find(|n| n.key == "object:s1:vid_disabled_desc")
        .expect("disabled described video");
    assert_eq!(vid_dis_desc.role, AccessRole::Image);
    assert_eq!(vid_dis_desc.label, "Archived clip");

    let vid_dis_bare = tree_t0
        .nodes
        .iter()
        .find(|n| n.key == "object:s1:vid_disabled_bare")
        .expect("disabled bare video");
    assert_eq!(vid_dis_bare.role, AccessRole::Image);
    assert_eq!(vid_dis_bare.label, "Video");

    // Delayed audio is omitted before start_ms, present inside [5000, 8000), omitted after end_ms.
    assert!(
        !tree_t0
            .nodes
            .iter()
            .any(|n| n.key == "object:s1:aud_delayed"),
        "delayed audio must not appear before start_ms"
    );

    p.handle(&Input::Tick { ms: 5500 });
    let tree_mid = tree_for(&p, false, false);
    let aud_mid = tree_mid
        .nodes
        .iter()
        .find(|n| n.key == "object:s1:aud_delayed")
        .expect("delayed audio inside timing window");
    assert_eq!(aud_mid.role, AccessRole::Text);
    assert_eq!(aud_mid.label, "Late narration cue");

    p.handle(&Input::Tick { ms: 3000 });
    let tree_after = tree_for(&p, false, false);
    assert!(
        !tree_after
            .nodes
            .iter()
            .any(|n| n.key == "object:s1:aud_delayed"),
        "delayed audio must be omitted after end_ms"
    );
}

#[test]
fn m67_s8_drawer_tabs_nest_in_tablist_without_aria_pressed() {
    let text = json!({
        "schema_version": 1,
        "id": "tablist-test",
        "title": "Tablist Test",
        "glossary": [{ "id": "g1", "term": "Term", "definition": "Def" }],
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [
                { "id": "s1", "title": "First", "objects": [] },
                { "id": "s2", "title": "Second", "objects": [] }
            ]
        }]
    })
    .to_string();
    let mut c = Course::from_json(&text).expect("valid course");

    // Modal drawer (Classic layout)
    let p_classic = player(&c);
    let mut frame_classic = PlayerFrame::new();
    frame_classic.open_drawer();
    frame_classic
        .focus_mut()
        .rebuild(&p_classic, true, true, true);
    let tree_classic = build_access_tree(&p_classic, &frame_classic, &[], true, true);

    // Docked sidebar (Sidebar layout, drawer closed, docked_menu enabled)
    c.player.layout = coursecraft_course::PlayerLayout::Sidebar;
    let p_sidebar = player(&c);
    let mut frame_sidebar = PlayerFrame::new();
    let mut vis = frame_sidebar.focus().chrome_visibility();
    vis.docked_menu = true;
    frame_sidebar.focus_mut().set_chrome_visibility(vis);
    frame_sidebar
        .focus_mut()
        .rebuild(&p_sidebar, true, true, false);
    assert!(!frame_sidebar.drawer_open());
    let tree_sidebar = build_access_tree(&p_sidebar, &frame_sidebar, &[], true, true);

    for (mode, tree) in [("modal", &tree_classic), ("sidebar", &tree_sidebar)] {
        let tablist_pos = tree
            .nodes
            .iter()
            .position(|n| n.key == "chrome:drawer-tablist" && n.role == AccessRole::TabList)
            .unwrap_or_else(|| panic!("{mode}: expected chrome:drawer-tablist TabList node"));
        let tablist = &tree.nodes[tablist_pos];
        assert!(is_container_role(tablist.role));
        assert!(!tablist.is_disabled_input());
        assert_eq!(tablist.target, None);
        assert!(tablist.screen);

        let tabs: Vec<(usize, &AccessNode)> = tree
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.role == AccessRole::Tab)
            .collect();
        assert!(tabs.len() >= 2, "{mode}: expected multiple drawer tabs");
        for (pos, tab) in tabs {
            assert!(
                pos > tablist_pos,
                "{mode}: tab {} must follow tablist",
                tab.key
            );
            assert_eq!(
                dom_parent_key(tree, tab),
                Some("chrome:drawer-tablist"),
                "{mode}: tab {} must nest under tablist",
                tab.key
            );
            assert_eq!(
                super::access_aria_pressed(tab.role, tab.pressed, tab.checked),
                None,
                "{mode}: tab {} must not expose aria-pressed",
                tab.key
            );
        }
    }
}

#[test]
fn m67_s8_locked_next_and_drawer_row_use_disabled_and_current_flags() {
    let text = json!({
        "schema_version": 1,
        "id": "locked-test",
        "title": "Locked Test",
        "player": { "navigation": "locked" },
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [
                { "id": "s1", "title": "First", "objects": [], "duration_ms": 5000, "player": { "next_requires": { "kind": "timeline_ends" } } },
                { "id": "s2", "title": "Second", "objects": [] }
            ]
        }]
    })
    .to_string();
    let c = Course::from_json(&text).expect("valid course");
    let p = player(&c);

    // Strip with drawer closed: Next is locked.
    let strip_tree = tree_for(&p, true, true);
    let next = find(&strip_tree, |n| n.key == "chrome:next").expect("next button");
    assert!(next.disabled, "locked Next must set disabled=true");
    assert!(!next.is_disabled_input(), "locked Next must stay tabbable");
    assert_eq!(
        next.value, None,
        "locked Next keeps value=None (aria-disabled already announces unavailable)"
    );
    assert_eq!(
        next.hint.as_deref(),
        Some("Complete this slide to continue"),
        "locked Next must expose its tooltip in hint"
    );

    // Drawer open: current row and locked row.
    let mut frame = PlayerFrame::new();
    frame.open_drawer();
    frame.focus_mut().rebuild(&p, true, true, true);
    let tree = build_access_tree(&p, &frame, &[], true, true);

    let row_current = find(&tree, |n| n.key == "chrome:drawer-row:s1").expect("current drawer row");
    assert!(
        row_current.current,
        "current slide row must set current=true"
    );
    assert!(!row_current.disabled);
    assert_eq!(row_current.value, None);

    let row_locked = find(&tree, |n| n.key == "chrome:drawer-row:s2").expect("locked drawer row");
    assert!(
        row_locked.disabled,
        "locked slide row must set disabled=true"
    );
    assert!(!row_locked.current);
    assert_eq!(row_locked.value, None);
}

#[test]
fn m67_s8_seek_and_volume_expose_min_max_now_and_stay_button_sliders() {
    let text = json!({
        "schema_version": 1,
        "id": "slider-test",
        "title": "Slider Test",
        "variables": [{ "name": "v1", "value": 4.0 }],
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Sliders",
                "duration_ms": 10000,
                "objects": [{
                    "id": "sl1",
                    "description": "Slide slider",
                    "kind": {
                        "type": "slider",
                        "variable": "v1",
                        "min": 0.0,
                        "max": 10.0,
                        "step": 1.0
                    },
                    "frame": { "x": 10.0, "y": 10.0, "w": 200.0, "h": 40.0 }
                }]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&text).expect("valid course");
    let mut p = player(&c);
    p.handle(&Input::Tick { ms: 2500 });
    let tree = tree_for(&p, true, false);

    let seek = find(&tree, |n| n.key == "chrome:seek").expect("seek slider");
    assert_eq!(seek.role, AccessRole::Slider);
    assert!(seek.screen);
    assert!(!super::is_range_slider(seek));
    assert!(seek.options.iter().any(|(k, v)| k == "min" && v == "0"));
    assert!(seek.options.iter().any(|(k, v)| k == "max" && v == "10000"));
    assert!(seek.options.iter().any(|(k, v)| k == "now" && v == "2500"));

    let volume = find(&tree, |n| n.key == "chrome:volume").expect("volume slider");
    assert_eq!(volume.role, AccessRole::Slider);
    assert!(volume.screen);
    assert!(!super::is_range_slider(volume));
    assert!(volume.options.iter().any(|(k, v)| k == "min" && v == "0"));
    assert!(volume.options.iter().any(|(k, v)| k == "max" && v == "100"));
    assert!(volume.options.iter().any(|(k, _)| k == "now"));

    let slide_slider = find(&tree, |n| n.key == "object:s1:sl1").expect("slide slider");
    assert_eq!(slide_slider.role, AccessRole::Slider);
    assert!(!slide_slider.screen);
    assert!(super::is_range_slider(slide_slider));
}

#[test]
fn m67_s8_dom_description_id_is_valid_and_unique() {
    let keys = [
        "drag:s1:obj1",
        "drag:s1_obj1",
        "drag:s1-obj1",
        "hotspot:s1",
        "chrome:speed",
        "chrome:glossary-term:t1",
        ": :",
        "\x0c20_c",
    ];
    let mut ids = BTreeSet::new();
    for key in keys {
        let id = super::dom_description_id(key);
        assert!(id.starts_with("cc-desc-"), "{id}");
        assert!(
            id.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
            "invalid char in {id}"
        );
        assert!(ids.insert(id.clone()), "duplicate id {id} for {key}");
    }
}

fn m69_s8_link_text(id: &str, focus_order: Option<u32>) -> Value {
    let mut object = json!({
        "id": id,
        "kind": {
            "type": "text",
            "text": "Read more",
            "runs": [{
                "text": "Read more",
                "link": { "type": "url", "url": "https://example.com" }
            }]
        },
        "frame": { "x": 0.0, "y": 200.0, "w": 200.0, "h": 40.0 }
    });
    if let Some(order) = focus_order {
        object["focus_order"] = json!(order);
    }
    object
}

fn m69_s8_link_count(tree: &AccessTree) -> usize {
    tree.nodes
        .iter()
        .filter(|node| node.role == AccessRole::Link)
        .count()
}

fn m69_s8_tree_and_list(player: &Player<'_>) -> (AccessTree, Vec<FocusTarget>) {
    let mut frame = PlayerFrame::new();
    let drawer = frame.drawer_open();
    frame.focus_mut().rebuild(player, true, true, drawer);
    let items = compose(player);
    let tree = build_access_tree(player, &frame, &items, true, true);
    (tree, frame.focus().list().to_vec())
}

#[test]
fn m69_s8_ordered_link_text_is_read_before_an_unordered_button() {
    let course = course(json!([{
        "id": "s1",
        "title": "Links",
        "objects": [button_object("btn", "Go"), m69_s8_link_text("lt", Some(1))]
    }]));
    let player = player(&course);
    let (tree, list) = m69_s8_tree_and_list(&player);
    let object_targets: Vec<_> = targets(&tree)
        .into_iter()
        .filter(|t| matches!(t, FocusTarget::Link { .. } | FocusTarget::Object(_)))
        .collect();
    let list_targets: Vec<_> = list
        .into_iter()
        .filter(|t| matches!(t, FocusTarget::Link { .. } | FocusTarget::Object(_)))
        .collect();
    assert_eq!(object_targets, list_targets);
    assert!(matches!(object_targets[0], FocusTarget::Link { .. }));
    assert_eq!(m69_s8_link_count(&tree), 1);
}

#[test]
fn m69_s8_unordered_link_text_matches_the_focus_list_without_duplicates() {
    let course = course(json!([{
        "id": "s1",
        "title": "Links",
        "objects": [m69_s8_link_text("lt", None), button_object("btn", "Go")]
    }]));
    let player = player(&course);
    let (tree, list) = m69_s8_tree_and_list(&player);
    assert_eq!(targets(&tree), list);
    assert_eq!(m69_s8_link_count(&tree), 1);
}

#[test]
fn m69_s8_link_only_text_on_a_layer_matches_the_focus_list() {
    let course = course(json!([{
        "id": "s1",
        "title": "Layer links",
        "objects": [button_object("open", "Open")],
        "layers": [{
            "id": "modal",
            "name": "Modal",
            "objects": [m69_s8_link_text("lt", None), button_object("btn-layer", "Layer")]
        }],
        "triggers": [{
            "action": { "action": "show_layer", "layer": "modal" },
            "when": { "event": "click", "object": "open" }
        }]
    }]));
    let mut player = player(&course);
    player.handle(&Input::Click {
        object: "open".to_owned(),
    });
    let (tree, list) = m69_s8_tree_and_list(&player);
    assert_eq!(targets(&tree), list);
    assert_eq!(m69_s8_link_count(&tree), 1);
}

#[test]
fn m69_s8_disabled_radio_group_keeps_its_options() {
    let course = course_with_vars(json!([{ "id": "s1", "title": "S", "objects": [
        { "id": "off", "initial_state": "disabled", "states": [{ "name": "disabled" }],
          "kind": { "type": "radio_group", "variable": "v", "options": [
              { "label": "A", "value": "a" }, { "label": "B", "value": "b" } ] },
          "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 80.0 } }
    ] }]));
    let tree = tree_for(&player(&course), true, true);
    let node = tree
        .nodes
        .iter()
        .find(|n| n.role == AccessRole::RadioGroup)
        .expect("radio group node");
    assert!(node.is_disabled_input());
    assert_eq!(
        node.options,
        vec![
            ("a".to_owned(), "A".to_owned()),
            ("b".to_owned(), "B".to_owned())
        ]
    );
}

#[test]
fn word_bank_blanks_and_words_are_in_the_access_tree() {
    let course = course(json!([{
        "id": "s1",
        "title": "Word bank",
        "objects": [],
        "question": {
            "kind": "word_bank",
            "prompt": "Fill in the blanks.",
            "choices": [],
            "word_bank_text": "The cat {sat} and the dog {ran}.",
            "word_bank_distractors": ["slept", "jumped"]
        }
    }]));
    let mut player = player(&course);
    let tree = tree_for(&player, false, false);
    let blank = tree
        .nodes
        .iter()
        .find(|n| n.target == Some(FocusTarget::WordBankBlank(1)))
        .expect("blank 2 node");
    assert_eq!(blank.label, "Blank 2, empty");
    assert_eq!(blank.value.as_deref(), Some(""));

    // The sentence's plain words are text nodes interleaved with the
    // blanks in sentence order, before the bank words.
    let text_labels: Vec<&str> = tree
        .nodes
        .iter()
        .filter(|n| n.key.starts_with("word-bank-text:"))
        .map(|n| n.label.as_str())
        .collect();
    assert_eq!(text_labels, ["The cat", "and the dog", "."]);
    let pos_of = |pred: &dyn Fn(&AccessNode) -> bool| {
        tree.nodes.iter().position(pred).expect("node present")
    };
    let first_text = pos_of(&|n| n.key.starts_with("word-bank-text:"));
    let blank1 = pos_of(&|n| n.target == Some(FocusTarget::WordBankBlank(0)));
    let blank2 = pos_of(&|n| n.target == Some(FocusTarget::WordBankBlank(1)));
    let second_text = tree
        .nodes
        .iter()
        .position(|n| n.key.starts_with("word-bank-text:") && n.label.contains("dog"))
        .expect("second text node");
    let first_word = pos_of(&|n| matches!(n.target, Some(FocusTarget::WordBankWord(_))));
    assert!(
        first_text < blank1 && blank1 < second_text && second_text < blank2 && blank2 < first_word,
        "sentence reads in order: text@{first_text} blank1@{blank1} text@{second_text} blank2@{blank2} word@{first_word}"
    );

    let mut words: Vec<&str> = tree
        .nodes
        .iter()
        .filter(|n| matches!(n.target, Some(FocusTarget::WordBankWord(_))))
        .map(|n| n.label.as_str())
        .collect();
    words.sort_unstable();
    assert_eq!(words, ["jumped", "ran", "sat", "slept"]);

    player.handle(&Input::WordBankPlaced {
        blank: 0,
        word: Some(0),
    });
    let tree = tree_for(&player, false, false);
    let blank = tree
        .nodes
        .iter()
        .find(|n| n.target == Some(FocusTarget::WordBankBlank(0)))
        .expect("blank 1 node");
    assert_eq!(blank.label, "Blank 1, contains sat");
    assert_eq!(blank.value.as_deref(), Some("sat"));
    // The used word leaves the bank (reuse off): its chip is no longer a stop.
    assert!(
        !tree
            .nodes
            .iter()
            .any(|n| n.target == Some(FocusTarget::WordBankWord(0))),
        "used word still listed: {:?}",
        tree.nodes
            .iter()
            .map(|n| n.label.clone())
            .collect::<Vec<_>>()
    );

    // With no prompt at all the sentence itself is still read. (Built
    // directly: the `course`/`player` helpers are shadowed by the locals
    // above.)
    let empty_prompt_course = Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "access-test",
            "title": "Access Test",
            "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
                "id": "s1",
                "title": "Word bank",
                "objects": [],
                "question": {
                    "kind": "word_bank",
                    "prompt": "",
                    "choices": [],
                    "word_bank_text": "The cat {sat} and the dog {ran}.",
                    "word_bank_distractors": ["slept"]
                }
            }] }]
        })
        .to_string(),
    )
    .expect("valid course");
    let mut empty_prompt_player = Player::new(&empty_prompt_course).expect("valid player");
    empty_prompt_player.handle(&Input::Start);
    let tree = tree_for(&empty_prompt_player, false, false);
    let text_labels: Vec<&str> = tree
        .nodes
        .iter()
        .filter(|n| n.key.starts_with("word-bank-text:"))
        .map(|n| n.label.as_str())
        .collect();
    assert_eq!(text_labels, ["The cat", "and the dog", "."]);
}

#[test]
fn the_caption_style_button_is_a_labelled_button_with_its_current_choice() {
    use crate::focus::ChromeVisibility;
    use coursecraft_course::{CaptionBackground, CaptionPrefs, CaptionSize};
    let course = course(json!([{
        "id": "s1", "title": "One",
        "objects": [{
            "id": "narration",
            "kind": { "type": "audio", "src": "a.wav", "captions": "a.vtt" },
            "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 }
        }]
    }]));
    let player = player(&course);
    let mut frame = PlayerFrame::new();
    frame.set_caption_prefs(CaptionPrefs {
        size: CaptionSize::Large,
        background: CaptionBackground::Solid,
        language: None,
    });
    frame.focus_mut().set_chrome_visibility(ChromeVisibility {
        caption_style: true,
        ..ChromeVisibility::default()
    });
    let drawer = frame.drawer_open();
    frame.focus_mut().rebuild(&player, true, true, drawer);
    let items = compose(&player);
    let tree = build_access_tree(&player, &frame, &items, true, true);
    let node = tree
        .nodes
        .iter()
        .find(|n| n.key == "chrome:caption-style")
        .or_else(|| tree.nodes.iter().find(|n| n.label == "Caption text size"))
        .expect("caption style node");
    assert_eq!(node.role, AccessRole::Button);
    assert_eq!(node.label, "Caption text size");
    assert_eq!(node.value.as_deref(), Some("Large, Solid"));
    assert_eq!(
        node.target,
        Some(FocusTarget::Chrome(ChromeButton::CaptionStyle))
    );
}

#[test]
fn an_open_caption_menu_is_expanded_and_its_button_names_the_choice() {
    use crate::focus::ChromeVisibility;
    let course = course(json!([{
        "id": "s1", "title": "One",
        "objects": [{
            "id": "narration",
            "kind": { "type": "audio", "src": "a.wav", "captions": "a.vtt" },
            "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 }
        }]
    }]));
    let player = player(&course);
    let mut frame = PlayerFrame::new();
    frame.focus_mut().set_chrome_visibility(ChromeVisibility {
        caption_style: true,
        ..ChromeVisibility::default()
    });
    let drawer = frame.drawer_open();
    frame.focus_mut().rebuild(&player, true, true, drawer);
    let items = compose(&player);
    let node_of = |frame: &PlayerFrame| {
        build_access_tree(&player, frame, &items, true, true)
            .nodes
            .into_iter()
            .find(|n| n.key == "chrome:caption-style")
            .expect("caption style node")
    };
    assert_eq!(node_of(&frame).expanded, Some(false));
    frame.open_caption_menu();
    let first = node_of(&frame);
    assert_eq!(first.expanded, Some(true));
    assert_eq!(first.value.as_deref(), Some("Medium, Course default"));
}

#[test]
fn up_and_down_reach_the_caption_menu_from_its_dom_button() {
    use egui::Key;
    let target = FocusTarget::Chrome(ChromeButton::CaptionStyle);
    for key in [Key::ArrowUp, Key::ArrowDown, Key::Escape] {
        assert_eq!(
            dom_key_action(
                AccessRole::Button,
                "chrome:caption-style",
                &target,
                key,
                false,
                false,
                false
            ),
            DomKeyAction::Forward,
            "{key:?}"
        );
    }
    // Other chrome buttons leave Up and Down to the browser.
    let other = FocusTarget::Chrome(ChromeButton::Captions);
    assert_eq!(
        dom_key_action(
            AccessRole::Button,
            "chrome:captions",
            &other,
            Key::ArrowDown,
            false,
            false,
            false
        ),
        DomKeyAction::Ignore
    );
}

#[test]
fn m90b_3_captions_and_aa_have_distinct_accessible_names_and_tooltips() {
    use crate::focus::ChromeVisibility;
    let course = course(json!([{
        "id": "s1", "title": "One",
        "objects": [{
            "id": "narration",
            "kind": { "type": "audio", "src": "a.wav", "captions": "a.vtt" },
            "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 }
        }]
    }]));
    let player = player(&course);
    let mut frame = PlayerFrame::new();
    frame.focus_mut().set_chrome_visibility(ChromeVisibility {
        captions: true,
        caption_style: true,
        ..ChromeVisibility::default()
    });
    let drawer = frame.drawer_open();
    frame.focus_mut().rebuild(&player, true, true, drawer);
    let items = compose(&player);
    let tree = build_access_tree(&player, &frame, &items, true, true);
    let cc_node = tree
        .nodes
        .iter()
        .find(|n| n.key == "chrome:captions")
        .expect("captions node");
    let aa_node = tree
        .nodes
        .iter()
        .find(|n| n.key == "chrome:caption-style")
        .expect("caption-style node");
    assert_eq!(cc_node.label, "Captions on/off");
    assert_eq!(aa_node.label, "Caption text size");
    assert_ne!(cc_node.label, aa_node.label);
    assert_eq!(
        course.chrome_string("captionsTooltip"),
        "Captions on/off (C)"
    );
    assert_eq!(course.chrome_string("captionStyle"), "Caption text size");
    assert_ne!(
        course.chrome_string("captionsTooltip"),
        course.chrome_string("captionStyle")
    );
}

#[test]
fn hunt0191_b_merged_header_cell_access_rect_covers_span() {
    let table = json!({
        "id": "scores",
        "name": "Scores",
        "kind": {
            "type": "table",
            "columns": [0.5, 0.5],
            "rows": [
                {
                    "height": 0.4,
                    "cells": [
                        { "text": "Name", "col_span": 2 },
                        { "text": "" }
                    ]
                },
                {
                    "height": 0.6,
                    "cells": [
                        { "text": "Ada" },
                        { "text": "10" }
                    ]
                }
            ],
            "header_row": true
        },
        "frame": { "x": 0.0, "y": 0.0, "w": 400.0, "h": 200.0 }
    });
    let course = course(json!([{
        "id": "s1",
        "title": "Slide",
        "objects": [table]
    }]));
    let player = player(&course);
    let tree = tree_for(&player, false, false);
    let header = tree
        .nodes
        .iter()
        .find(|n| n.role == AccessRole::ColumnHeader && n.label == "Name")
        .expect("merged header column header node");
    assert!(
        (header.rect.width() - 400.0).abs() < 0.5,
        "merged header spans both 200 px columns; accessible rect is {:?}",
        header.rect
    );
}

/// A picture named by its alt text, with a state that has its own and one that has none.
fn lamp_course(initial: &str) -> Course {
    course(json!([{
        "id": "s1",
        "title": "Lamp",
        "objects": [{
            "id": "lamp",
            "kind": { "type": "image", "src": "off.png", "alt": "A lamp, off" },
            "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 },
            "initial_state": initial,
            "states": [
                { "name": "lit", "src": "on.png", "description": "A lamp, on" },
                { "name": "dim", "description": "  " }
            ]
        }]
    }]))
}

#[test]
fn a_state_with_its_own_alt_text_is_read_in_that_state() {
    for (initial, expected) in [
        ("normal", "A lamp, off"),
        ("lit", "A lamp, on"),
        ("dim", "A lamp, off"),
    ] {
        let course = lamp_course(initial);
        let player = player(&course);
        let tree = tree_for(&player, false, false);
        let node = find(&tree, |n| n.role == AccessRole::Image).expect("image");
        assert_eq!(node.label, expected, "state {initial}");
    }
}

#[test]
fn a_clickable_picture_reads_the_shown_states_alt_text() {
    let mut json = serde_json::to_value(lamp_course("normal")).expect("json");
    json["scenes"][0]["slides"][0]["triggers"] = json!([{
        "when": { "event": "click", "object": "lamp" },
        "action": { "action": "change_state", "object": "lamp", "state": "lit" }
    }]);
    let course = Course::from_json(&json.to_string()).expect("course");
    let mut player = player(&course);
    let label = |player: &Player<'_>| {
        let tree = tree_for(player, false, false);
        find(&tree, |n| {
            n.target == Some(FocusTarget::Object("lamp".to_owned()))
        })
        .expect("lamp")
        .label
        .clone()
    };
    assert_eq!(label(&player), "A lamp, off");
    player.handle(&Input::Click {
        object: "lamp".to_owned(),
    });
    assert_eq!(label(&player), "A lamp, on");
}

#[test]
fn a_held_enter_is_swallowed_on_the_buttons_that_press_once() {
    use crate::access::{DomKeyAction, dom_key_action};
    use egui::Key;
    let action = |button: ChromeButton, key: Key, repeat: bool| {
        let target = FocusTarget::Chrome(button);
        dom_key_action(
            AccessRole::Button,
            "chrome:x",
            &target,
            key,
            false,
            false,
            repeat,
        )
    };
    assert_eq!(
        action(ChromeButton::Next, Key::Enter, false),
        DomKeyAction::Ignore
    );
    assert_eq!(
        action(ChromeButton::Next, Key::Enter, true),
        DomKeyAction::Swallow
    );
    assert_eq!(
        action(ChromeButton::Submit, Key::Enter, true),
        DomKeyAction::Swallow
    );
    assert_eq!(
        action(ChromeButton::Mute, Key::Enter, true),
        DomKeyAction::Ignore
    );
    assert_eq!(
        action(ChromeButton::Next, Key::ArrowRight, true),
        DomKeyAction::Forward,
        "the arrow goes on with its repeat flag"
    );
}

/// `course` as resolving a language gives it when a part of it is off.
fn in_languages(course: &mut Course, player: &str, slides: &str, captions: &str) {
    course.language = Some(player.to_owned());
    course.shown = Some(coursecraft_course::ShownLanguage {
        tag: "it".to_owned(),
        slides: slides.to_owned(),
        captions: captions.to_owned(),
    });
}

fn lang_of<'a>(tree: &'a AccessTree, key: &str) -> Option<&'a str> {
    let node = tree.nodes.iter().find(|node| node.key == key);
    let keys: Vec<&str> = tree.nodes.iter().map(|node| node.key.as_str()).collect();
    node.unwrap_or_else(|| panic!("no {key} in {keys:?}"))
        .lang
        .as_deref()
}

#[test]
fn slide_nodes_name_their_language_when_it_is_not_the_players() {
    let unnamed = json!({
        "id": "clip",
        "kind": { "type": "video", "src": "clip.mp4" },
        "frame": { "x": 0.0, "y": 100.0, "w": 200.0, "h": 100.0 }
    });
    let mut course = course(json!([{
        "id": "s1", "title": "Slide title",
        "player": { "show_submit": true },
        "objects": [text_object("t1", "Words"), unnamed],
        "question": { "kind": "multiple_choice", "prompt": "Which one?",
            "choices": [{ "id": "a", "text": "This", "correct": true },
                        { "id": "b", "text": "That" }] }
    }]));
    in_languages(&mut course, "it-IT", "en", "en");
    let tree = tree_for(&player(&course), true, true);
    for key in ["object:s1:t1", "prompt:s1", "choice:s1:a", "choice:s1:b"] {
        assert_eq!(lang_of(&tree, key), Some("en"), "{key}");
    }
    // The title is the player's, and so are a word of its own on the slide and its buttons.
    for key in ["heading:s1", "object:s1:clip", "chrome:submit"] {
        assert_eq!(lang_of(&tree, key), None, "{key}");
    }

    // One language, or two names of it: no node says anything.
    for (player_tag, slides) in [("it", "it"), ("en-US", "en-us")] {
        in_languages(&mut course, player_tag, slides, slides);
        let tree = tree_for(&player(&course), true, true);
        assert!(tree.nodes.iter().all(|node| node.lang.is_none()));
    }
    course.shown = None;
    let tree = tree_for(&player(&course), true, true);
    assert!(tree.nodes.iter().all(|node| node.lang.is_none()));
}

#[test]
fn a_sentence_the_player_makes_with_a_word_of_the_slide_is_the_players() {
    let mut course = course(json!([{
        "id": "s1", "title": "Order", "player": { "show_submit": true },
        "question": { "kind": "sequence", "prompt": "Sort", "choices": [
            { "id": "a", "text": "First" }, { "id": "b", "text": "Second" }] }
    }]));
    in_languages(&mut course, "it", "en", "en");
    let player = player(&course);
    let tree = tree_for(&player, true, true);
    let moves: Vec<_> = tree
        .nodes
        .iter()
        .filter(|node| node.key.starts_with("sequence:"))
        .collect();
    assert!(!moves.is_empty());
    assert!(moves.iter().all(|node| node.lang.is_none()));
    assert_eq!(lang_of(&tree, "prompt:s1"), Some("en"));
}

/// What stands inside an element with a language says its own, or it would be read in that one.
#[test]
fn the_players_words_inside_a_dialog_of_the_slide_name_their_own_language() {
    let mut course = course(json!([{
        "id": "s1", "title": "Slide",
        "objects": [{
            "id": "pic",
            "kind": { "type": "image", "src": "a.png", "alt": "A bridge", "zoomable": true },
            "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
        }]
    }]));
    in_languages(&mut course, "it", "en", "en");
    let mut player = player(&course);
    player.handle(&Input::Click {
        object: "pic".into(),
    });
    assert_eq!(player.zoomed_object(), Some("pic"));
    let tree = tree_for(&player, true, true);
    assert_eq!(lang_of(&tree, "dialog:zoom:pic"), Some("en"));
    let close = tree
        .nodes
        .iter()
        .find(|node| node.key == "chrome:close-zoom")
        .expect("close button");
    assert_eq!(dom_parent_key(&tree, close), Some("dialog:zoom:pic"));
    assert_eq!(close.lang.as_deref(), Some("it"));
}

#[test]
fn feedback_is_spoken_in_the_language_of_the_slides_after_the_players_result() {
    let mut course = course(json!([{
        "id": "s1", "title": "Slide", "player": { "show_submit": true },
        "layers": [{ "id": "yes", "name": "Yes", "objects": [text_object("fb", "Well done")] }],
        "question": { "kind": "multiple_choice", "prompt": "Which one?", "points": 1,
            "correct_layer": "yes",
            "choices": [{ "id": "a", "text": "This", "correct": true },
                        { "id": "b", "text": "That" }] }
    }]));
    in_languages(&mut course, "it", "en", "en");
    let mut player = player(&course);
    let before = tree_for(&player, true, true);
    player.handle(&Input::SelectChoice { choice: "a".into() });
    player.handle(&Input::Submit);
    let after = tree_for(&player, true, true);
    let spoken = super::announcement_pieces(Some(&before), &after, &player);
    let languages: Vec<Option<&str>> = spoken.iter().map(|piece| piece.lang.as_deref()).collect();
    assert_eq!(languages, [None, Some("en")], "{spoken:?}");
    assert_eq!(spoken[1].text, "Well done");
    let whole: String = spoken.iter().map(|piece| piece.text.as_str()).collect();
    assert_eq!(announcement(Some(&before), &after, &player), Some(whole));
}

#[test]
fn m112_s3b_next_button_tooltip_and_access_value_when_video_locked() {
    let text = json!({
        "schema_version": 1,
        "id": "m112-s3b-next-access",
        "title": "Next Access",
        "player": { "next_requires": { "kind": "videos_watched" } },
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [
                {
                    "id": "s1",
                    "title": "Video Slide",
                    "duration_ms": 5000,
                    "objects": [{
                        "id": "v1",
                        "kind": { "type": "video", "src": "v.mp4", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
                    }]
                },
                { "id": "s2", "title": "After", "objects": [] }
            ]
        }]
    })
    .to_string();
    let c = Course::from_json(&text).expect("course");
    let mut p = player(&c);

    // Locked by video guard.
    let tree = tree_for(&p, true, true);
    let next = find(&tree, |n| n.key == "chrome:next").expect("next button");
    assert!(next.disabled);
    assert_eq!(next.value, None);
    assert_eq!(
        next.hint.as_deref(),
        Some("Watch all videos on this slide to continue")
    );

    // Unlocked after video completes (or fails).
    p.handle(&Input::MediaFailed {
        object: "v1".into(),
    });
    let tree_after = tree_for(&p, true, true);
    let next_after = find(&tree_after, |n| n.key == "chrome:next").expect("next button");
    assert!(!next_after.disabled);
    assert_eq!(next_after.value, None);
    assert_eq!(next_after.hint, None);

    // Contrast: timeline_ends uses nextLockedTooltip.
    let tl_text = json!({
        "schema_version": 1,
        "id": "m112-s3b-tl-access",
        "title": "Timeline Access",
        "player": { "next_requires": { "kind": "timeline_ends" } },
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [
                { "id": "s1", "title": "First", "duration_ms": 5000, "objects": [] },
                { "id": "s2", "title": "Second", "objects": [] }
            ]
        }]
    })
    .to_string();
    let tl_c = Course::from_json(&tl_text).expect("course");
    let tl_p = player(&tl_c);
    let tl_tree = tree_for(&tl_p, true, true);
    let tl_next = find(&tl_tree, |n| n.key == "chrome:next").expect("next button");
    assert!(tl_next.disabled);
    assert_eq!(tl_next.value, None);
    assert_eq!(
        tl_next.hint.as_deref(),
        Some("Complete this slide to continue")
    );
}
