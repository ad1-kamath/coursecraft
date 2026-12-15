use coursecraft_course::{Course, Link, Value};
use serde_json::{Value as Json, json};

use crate::{BlockReason, Input, Player, Trace, TraceOutcome};

fn shape_json(id: &str, x: f32, y: f32, w: f32, h: f32) -> Json {
    json!({
        "id": id,
        "kind": { "type": "button", "label": id, "fill": "#224466" },
        "frame": { "x": x, "y": y, "w": w, "h": h },
        "description": id
    })
}

fn click_set_var(_id: &str, object: &str, var: &str, value: &str) -> Json {
    json!({
        "when": { "event": "click", "object": object },
        "action": { "action": "set_variable", "variable": var, "value": value }
    })
}

fn click_show_layer(_id: &str, object: &str, layer: &str) -> Json {
    json!({
        "when": { "event": "click", "object": object },
        "action": { "action": "show_layer", "layer": layer }
    })
}

fn click_hide_layer(_id: &str, object: &str, layer: &str) -> Json {
    json!({
        "when": { "event": "click", "object": object },
        "action": { "action": "hide_layer", "layer": layer }
    })
}

fn make_course(layers: Vec<Json>, extra_objects: Vec<Json>, extra_triggers: Vec<Json>) -> Course {
    let mut objects = vec![
        shape_json("b1", 40.0, 40.0, 120.0, 60.0),
        shape_json("b2", 200.0, 40.0, 120.0, 60.0),
    ];
    objects.extend(extra_objects);

    let mut triggers = vec![
        click_set_var("t-b1", "b1", "clicked", "b1"),
        click_set_var("t-b2", "b2", "clicked", "b2"),
    ];
    triggers.extend(extra_triggers);

    let doc = json!({
        "schema_version": 1,
        "id": "m95-t6-logic",
        "title": "M95 T6 Logic",
        "variables": [
            { "name": "clicked", "value": "" }
        ],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": objects,
                "triggers": triggers,
                "layers": layers
            }]
        }]
    });
    Course::from_json(&doc.to_string()).expect("valid course")
}

#[test]
fn m95_t6_hidden_base_object_blocks_draw_clicks_focus_and_keeps_sibling_live() {
    let layer = json!({
        "id": "l1",
        "name": "L1",
        "hidden_base_objects": ["b1"],
        "objects": [shape_json("l1-close", 400.0, 40.0, 120.0, 60.0)],
        "triggers": [click_hide_layer("t-close", "l1-close", "l1")]
    });
    let course = make_course(
        vec![layer],
        vec![shape_json("show-l1", 40.0, 140.0, 120.0, 60.0)],
        vec![click_show_layer("t-show-l1", "show-l1", "l1")],
    );

    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    assert!(player.sample_object("b1").is_some());
    assert!(player.sample_object("b2").is_some());

    // Show layer l1 which hides b1 only.
    player.handle(&Input::Click {
        object: "show-l1".to_owned(),
    });
    assert!(!player.base_objects_hidden());
    assert!(player.base_object_hidden("b1"));
    assert!(!player.base_object_hidden("b2"));
    assert!(player.sample_object("b1").is_none());
    assert!(player.sample_object("b2").is_some());

    // Click on b1 is blocked with BaseHiddenByLayer.
    let mut trace = Trace::new();
    let _effects = player.handle_traced(
        &Input::Click {
            object: "b1".to_owned(),
        },
        &mut trace,
    );
    assert!(trace.entries.iter().any(|entry| matches!(
        &entry.outcome,
        TraceOutcome::InputBlocked {
            reason: BlockReason::BaseHiddenByLayer { object },
            ..
        } if object == "b1"
    )));
    assert_eq!(
        player.variable("clicked"),
        Some(&Value::Text(String::new()))
    );

    // Sibling b2 remains clickable and fires its trigger.
    player.handle(&Input::Click {
        object: "b2".to_owned(),
    });
    assert_eq!(
        player.variable("clicked"),
        Some(&Value::Text("b2".to_owned()))
    );

    // keyboard_objects() omits b1 and includes b2.
    let kbd = player.keyboard_objects();
    assert!(!kbd.iter().any(|id| id == "b1"));
    assert!(kbd.iter().any(|id| id == "b2"));

    // Hiding l1 restores b1.
    player.handle(&Input::Click {
        object: "l1-close".to_owned(),
    });
    assert!(!player.base_object_hidden("b1"));
    assert!(player.sample_object("b1").is_some());
    assert!(player.keyboard_objects().iter().any(|id| id == "b1"));
}

#[test]
fn m95_t6_multiple_visible_layers_union_hidden_base_objects() {
    let layer_a = json!({
        "id": "la",
        "name": "Layer A",
        "hide_other_layers": false,
        "hidden_base_objects": ["b1"],
        "objects": [shape_json("hide-la", 400.0, 40.0, 100.0, 40.0)],
        "triggers": [click_hide_layer("t-hide-la", "hide-la", "la")]
    });
    let layer_b = json!({
        "id": "lb",
        "name": "Layer B",
        "hide_other_layers": false,
        "hidden_base_objects": ["b2"]
    });
    let course = make_course(
        vec![layer_a, layer_b],
        vec![
            shape_json("b3", 360.0, 40.0, 120.0, 60.0),
            shape_json("show-la", 40.0, 140.0, 100.0, 40.0),
            shape_json("show-lb", 160.0, 140.0, 100.0, 40.0),
        ],
        vec![
            click_show_layer("t-show-la", "show-la", "la"),
            click_show_layer("t-show-lb", "show-lb", "lb"),
        ],
    );

    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    player.handle(&Input::Click {
        object: "show-la".to_owned(),
    });
    player.handle(&Input::Click {
        object: "show-lb".to_owned(),
    });

    // Both b1 and b2 hidden, b3 remains live.
    assert!(player.base_object_hidden("b1"));
    assert!(player.base_object_hidden("b2"));
    assert!(!player.base_object_hidden("b3"));
    assert!(player.sample_object("b1").is_none());
    assert!(player.sample_object("b2").is_none());
    assert!(player.sample_object("b3").is_some());

    // Hiding la reveals b1 while b2 stays hidden.
    player.handle(&Input::Click {
        object: "hide-la".to_owned(),
    });
    assert!(!player.base_object_hidden("b1"));
    assert!(player.base_object_hidden("b2"));
    assert!(player.sample_object("b1").is_some());
    assert!(player.sample_object("b2").is_none());
}

#[test]
fn m95_t6_hide_base_objects_all_switch_still_wins_and_unknown_id_ignored() {
    let marker = json!({
        "id": "m1",
        "kind": { "type": "marker", "title": "Info", "body": "Marker body" },
        "frame": { "x": 360.0, "y": 40.0, "w": 36.0, "h": 36.0 }
    });
    let layer_all = json!({
        "id": "l-all",
        "name": "Hide All",
        "hide_base_objects": true,
        "hidden_base_objects": ["b1"],
        "objects": [shape_json("close-all", 500.0, 40.0, 100.0, 40.0)],
        "triggers": [click_hide_layer("t-close-all", "close-all", "l-all")]
    });
    let layer_partial = json!({
        "id": "l-partial",
        "name": "Partial",
        "hide_base_objects": false,
        "hidden_base_objects": ["does-not-exist", "m1"]
    });

    let course = make_course(
        vec![layer_all, layer_partial],
        vec![
            marker,
            shape_json("show-all", 40.0, 140.0, 100.0, 40.0),
            shape_json("show-partial", 160.0, 140.0, 100.0, 40.0),
        ],
        vec![
            click_show_layer("t-show-all", "show-all", "l-all"),
            click_show_layer("t-show-partial", "show-partial", "l-partial"),
        ],
    );

    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);

    // Open base marker m1 first.
    player.handle(&Input::MarkerToggled {
        object: "m1".to_owned(),
    });
    assert_eq!(player.marker_open(), Some("m1"));

    // Show layer_all: hide_base_objects: true wins for all base objects.
    player.handle(&Input::Click {
        object: "show-all".to_owned(),
    });
    assert!(player.base_objects_hidden());
    assert!(player.base_object_hidden("b1"));
    assert!(player.base_object_hidden("b2"));
    assert!(player.sample_object("b2").is_none());
    assert_eq!(player.marker_open(), None);

    // Hide layer_all, re-open marker m1, then show layer_partial (unknown id + m1).
    player.handle(&Input::Click {
        object: "close-all".to_owned(),
    });
    player.handle(&Input::MarkerToggled {
        object: "m1".to_owned(),
    });
    assert_eq!(player.marker_open(), Some("m1"));

    player.handle(&Input::Click {
        object: "show-partial".to_owned(),
    });
    assert!(!player.base_object_hidden("b1"));
    assert!(!player.base_object_hidden("b2"));
    assert!(player.base_object_hidden("m1"));
    // Unknown id does not crash and hides nothing; open marker m1 clears silently.
    assert!(player.sample_object("b1").is_some());
    assert!(player.sample_object("b2").is_some());
    assert_eq!(player.marker_open(), None);
}

#[test]
fn m95_t6_interactive_group_member_hidden_blocks_click_hover_and_links() {
    let doc = json!({
        "schema_version": 1,
        "id": "m95-t6-group-hidden",
        "title": "M95 T6 Group Hidden",
        "variables": [
            { "name": "clicked", "value": "" },
            { "name": "hovered", "value": "" }
        ],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "groups": [
                    { "id": "g1", "interactive": true }
                ],
                "objects": [
                    {
                        "id": "m1",
                        "group": "g1",
                        "kind": {
                            "type": "text",
                            "text": "Go",
                            "runs": [{
                                "text": "Go",
                                "link": { "type": "slide", "slide": "s2" }
                            }]
                        },
                        "frame": { "x": 40.0, "y": 40.0, "w": 120.0, "h": 40.0 }
                    },
                    {
                        "id": "m2",
                        "group": "g1",
                        "kind": { "type": "button", "label": "M2", "fill": "#224466" },
                        "frame": { "x": 180.0, "y": 40.0, "w": 120.0, "h": 40.0 }
                    },
                    shape_json("show-l1", 40.0, 120.0, 120.0, 40.0),
                    shape_json("show-l2", 180.0, 120.0, 120.0, 40.0)
                ],
                "triggers": [
                    click_set_var("t-g1", "g1", "clicked", "g1"),
                    click_set_var("t-m1", "m1", "clicked", "m1"),
                    click_set_var("t-m2", "m2", "clicked", "m2"),
                    {
                        "when": { "event": "hover_start", "object": "g1" },
                        "action": { "action": "set_variable", "variable": "hovered", "value": "g1" }
                    },
                    {
                        "when": { "event": "hover_start", "object": "m1" },
                        "action": { "action": "set_variable", "variable": "hovered", "value": "m1" }
                    },
                    {
                        "when": { "event": "hover_end", "object": "m1" },
                        "action": { "action": "set_variable", "variable": "hovered", "value": "m1-end" }
                    },
                    click_show_layer("t-show-l1", "show-l1", "l1"),
                    click_show_layer("t-show-l2", "show-l2", "l2")
                ],
                "layers": [
                    {
                        "id": "l1",
                        "name": "L1",
                        "hide_other_layers": false,
                        "hidden_base_objects": ["m1"]
                    },
                    {
                        "id": "l2",
                        "name": "L2",
                        "hide_other_layers": false,
                        "hidden_base_objects": ["m2"]
                    }
                ]
            }, {
                "id": "s2",
                "title": "Slide 2"
            }]
        }]
    });
    let course = Course::from_json(&doc.to_string()).expect("valid course");
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);

    // An empty base interactive group (e.g. via new_unvalidated preview) with no
    // visible layers must not be misdiagnosed as BaseHiddenByLayer.
    let empty_group_doc = json!({
        "schema_version": 1,
        "id": "m95-t6-empty-group",
        "title": "M95 T6 Empty Group",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "groups": [{ "id": "g-empty", "interactive": true }]
            }]
        }]
    });
    let empty_group_course = Course::from_json(&empty_group_doc.to_string()).expect("parses");
    let mut empty_player = Player::new_unvalidated(&empty_group_course);
    empty_player.handle(&Input::Start);
    let mut empty_trace = Trace::new();
    let _ = empty_player.handle_traced(
        &Input::Click {
            object: "g-empty".to_owned(),
        },
        &mut empty_trace,
    );
    assert!(!empty_trace.entries.iter().any(|entry| matches!(
        &entry.outcome,
        TraceOutcome::InputBlocked {
            reason: BlockReason::BaseHiddenByLayer { .. },
            ..
        }
    )));

    // Before showing l1, m1's link is exposed.
    assert!(player.link_objects().iter().any(|(id, _)| id == "m1"));

    // Show l1, which hides only m1 while sibling m2 remains live.
    player.handle(&Input::Click {
        object: "show-l1".to_owned(),
    });
    assert!(!player.link_objects().iter().any(|(id, _)| id == "m1"));

    // Clicking hidden member m1 is blocked with BaseHiddenByLayer and fires no triggers.
    let mut click_m1_trace = Trace::new();
    let _ = player.handle_traced(
        &Input::Click {
            object: "m1".to_owned(),
        },
        &mut click_m1_trace,
    );
    assert!(click_m1_trace.entries.iter().any(|entry| matches!(
        &entry.outcome,
        TraceOutcome::InputBlocked {
            reason: BlockReason::BaseHiddenByLayer { object },
            ..
        } if object == "m1"
    )));
    assert_eq!(
        player.variable("clicked"),
        Some(&Value::Text(String::new()))
    );

    // Hovering hidden member m1 (start and end) is blocked with BaseHiddenByLayer.
    for hover_input in [
        Input::HoverStart {
            object: "m1".to_owned(),
        },
        Input::HoverEnd {
            object: "m1".to_owned(),
        },
    ] {
        let mut hover_trace = Trace::new();
        let _ = player.handle_traced(&hover_input, &mut hover_trace);
        assert!(hover_trace.entries.iter().any(|entry| matches!(
            &entry.outcome,
            TraceOutcome::InputBlocked {
                reason: BlockReason::BaseHiddenByLayer { object },
                ..
            } if object == "m1"
        )));
    }
    assert_eq!(
        player.variable("hovered"),
        Some(&Value::Text(String::new()))
    );

    // Clicking a link on hidden member m1 is blocked and does not jump slides.
    let mut link_trace = Trace::new();
    let _ = player.handle_traced(
        &Input::LinkClicked {
            object: "m1".to_owned(),
            link: Link::Slide {
                slide: "s2".to_owned(),
            },
        },
        &mut link_trace,
    );
    assert!(link_trace.entries.iter().any(|entry| matches!(
        &entry.outcome,
        TraceOutcome::InputBlocked {
            reason: BlockReason::BaseHiddenByLayer { object },
            ..
        } if object == "m1"
    )));
    assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s1"));

    // Unhidden member m2 and the group g1 itself remain clickable.
    player.handle(&Input::Click {
        object: "m2".to_owned(),
    });
    assert_eq!(
        player.variable("clicked"),
        Some(&Value::Text("m2".to_owned()))
    );

    player.handle(&Input::Click {
        object: "g1".to_owned(),
    });
    assert_ne!(
        player.variable("clicked"),
        Some(&Value::Text(String::new()))
    );

    // Showing l2 hides m2 as well; now all members of g1 are hidden so g1 is blocked.
    player.handle(&Input::Click {
        object: "show-l2".to_owned(),
    });
    let mut click_g1_trace = Trace::new();
    let _ = player.handle_traced(
        &Input::Click {
            object: "g1".to_owned(),
        },
        &mut click_g1_trace,
    );
    assert!(click_g1_trace.entries.iter().any(|entry| matches!(
        &entry.outcome,
        TraceOutcome::InputBlocked {
            reason: BlockReason::BaseHiddenByLayer { object },
            ..
        } if object == "g1"
    )));
}
