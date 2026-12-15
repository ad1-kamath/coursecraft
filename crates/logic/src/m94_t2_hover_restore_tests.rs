//! M94 T2: `Event::HoverStart { restore_on_end: true }` runtime semantics.

use coursecraft_course::Course;
use serde_json::{Value as Json, json};

use crate::{Effect, Input, Player};

fn course_with_slides(slides: Json) -> Course {
    let json = json!({
        "schema_version": 1,
        "id": "m94-t2",
        "title": "M94 T2",
        "scenes": [{ "id": "sc", "title": "Scene", "slides": slides }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

fn started(course: &Course) -> Player<'_> {
    let mut p = Player::new(course).expect("player");
    p.handle(&Input::Start);
    p
}

fn shape_with_states(id: &str, states: &[&str]) -> Json {
    let state_defs: Vec<Json> = states
        .iter()
        .map(|name| json!({ "name": name, "fill": "#336699" }))
        .collect();
    json!({
        "id": id,
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#CCCCCC" },
        "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 40.0 },
        "states": state_defs
    })
}

#[test]
fn m94_t2_hover_end_restores_state_changed_by_hover_start() {
    let c = course_with_slides(json!([{
        "id": "s1",
        "title": "Slide 1",
        "objects": [
            shape_with_states("btn", &["glow"]),
            shape_with_states("tip", &["shown"])
        ],
        "triggers": [{
            "when": { "event": "hover_start", "object": "btn", "restore_on_end": true },
            "action": { "action": "change_state", "object": "tip", "state": "shown" }
        }]
    }]));
    let mut p = started(&c);
    assert_eq!(p.object_state("tip"), Some("normal"));

    let fx_start = p.handle(&Input::HoverStart {
        object: "btn".into(),
    });
    assert_eq!(p.object_state("tip"), Some("shown"));
    assert!(fx_start.iter().any(|e| matches!(
        e,
        Effect::StateChanged { object, state } if object == "tip" && state == "shown"
    )));

    let fx_end = p.handle(&Input::HoverEnd {
        object: "btn".into(),
    });
    assert_eq!(p.object_state("tip"), Some("normal"));
    assert!(fx_end.iter().any(|e| matches!(
        e,
        Effect::StateChanged { object, state } if object == "tip" && state == "normal"
    )));
}

#[test]
fn m94_t2_hover_end_does_not_restore_when_another_trigger_changed_state() {
    let c = course_with_slides(json!([{
        "id": "s1",
        "title": "Slide 1",
        "objects": [
            shape_with_states("btn", &[]),
            shape_with_states("other", &[]),
            shape_with_states("tip", &["shown", "locked"])
        ],
        "triggers": [
            {
                "when": { "event": "hover_start", "object": "btn", "restore_on_end": true },
                "action": { "action": "change_state", "object": "tip", "state": "shown" }
            },
            {
                "when": { "event": "click", "object": "other" },
                "action": { "action": "change_state", "object": "tip", "state": "locked" }
            }
        ]
    }]));
    let mut p = started(&c);
    p.handle(&Input::HoverStart {
        object: "btn".into(),
    });
    assert_eq!(p.object_state("tip"), Some("shown"));

    p.handle(&Input::Click {
        object: "other".into(),
    });
    assert_eq!(p.object_state("tip"), Some("locked"));

    p.handle(&Input::HoverEnd {
        object: "btn".into(),
    });
    assert_eq!(p.object_state("tip"), Some("locked"));
}

#[test]
fn m94_t2_hover_end_does_not_restore_after_aba_state_change() {
    let c = course_with_slides(json!([{
        "id": "s1",
        "title": "Slide 1",
        "objects": [
            shape_with_states("btn", &[]),
            shape_with_states("other1", &[]),
            shape_with_states("other2", &[]),
            shape_with_states("tip", &["shown", "alt"])
        ],
        "triggers": [
            {
                "when": { "event": "hover_start", "object": "btn", "restore_on_end": true },
                "action": { "action": "change_state", "object": "tip", "state": "shown" }
            },
            {
                "when": { "event": "click", "object": "other1" },
                "action": { "action": "change_state", "object": "tip", "state": "alt" }
            },
            {
                "when": { "event": "click", "object": "other2" },
                "action": { "action": "change_state", "object": "tip", "state": "shown" }
            }
        ]
    }]));
    let mut p = started(&c);
    p.handle(&Input::HoverStart {
        object: "btn".into(),
    });
    assert_eq!(p.object_state("tip"), Some("shown"));

    // A -> B -> A while hovered: tip returns to "shown", but another trigger changed it.
    p.handle(&Input::Click {
        object: "other1".into(),
    });
    assert_eq!(p.object_state("tip"), Some("alt"));
    p.handle(&Input::Click {
        object: "other2".into(),
    });
    assert_eq!(p.object_state("tip"), Some("shown"));

    p.handle(&Input::HoverEnd {
        object: "btn".into(),
    });
    assert_eq!(p.object_state("tip"), Some("shown"));
}

#[test]
fn m94_t2_hover_end_restores_several_objects() {
    let c = course_with_slides(json!([{
        "id": "s1",
        "title": "Slide 1",
        "objects": [
            shape_with_states("btn", &["glow"]),
            shape_with_states("tip1", &["shown"]),
            shape_with_states("tip2", &["active"])
        ],
        "triggers": [
            {
                "when": { "event": "hover_start", "object": "btn", "restore_on_end": true },
                "action": { "action": "change_state", "object": "btn", "state": "glow" }
            },
            {
                "when": { "event": "hover_start", "object": "btn", "restore_on_end": true },
                "action": { "action": "change_state", "object": "tip1", "state": "shown" }
            },
            {
                "when": { "event": "hover_start", "object": "btn", "restore_on_end": true },
                "action": { "action": "change_state", "object": "tip2", "state": "active" }
            }
        ]
    }]));
    let mut p = started(&c);
    p.handle(&Input::HoverStart {
        object: "btn".into(),
    });
    assert_eq!(p.object_state("btn"), Some("glow"));
    assert_eq!(p.object_state("tip1"), Some("shown"));
    assert_eq!(p.object_state("tip2"), Some("active"));

    p.handle(&Input::HoverEnd {
        object: "btn".into(),
    });
    assert_eq!(p.object_state("btn"), Some("normal"));
    assert_eq!(p.object_state("tip1"), Some("normal"));
    assert_eq!(p.object_state("tip2"), Some("normal"));
}

#[test]
fn m94_t2_hover_restore_false_leaves_state_changed() {
    let c = course_with_slides(json!([{
        "id": "s1",
        "title": "Slide 1",
        "objects": [
            shape_with_states("btn", &[]),
            shape_with_states("tip", &["shown"])
        ],
        "triggers": [{
            "when": { "event": "hover_start", "object": "btn" },
            "action": { "action": "change_state", "object": "tip", "state": "shown" }
        }]
    }]));
    let mut p = started(&c);
    p.handle(&Input::HoverStart {
        object: "btn".into(),
    });
    assert_eq!(p.object_state("tip"), Some("shown"));

    p.handle(&Input::HoverEnd {
        object: "btn".into(),
    });
    assert_eq!(p.object_state("tip"), Some("shown"));
}

fn grouped_shape(id: &str, group: &str, states: &[&str]) -> Json {
    let mut obj = shape_with_states(id, states);
    obj["group"] = json!(group);
    obj
}

#[test]
fn m94_t2_hover_restore_interactive_group_and_member_trigger() {
    let c = course_with_slides(json!([{
        "id": "s1",
        "title": "Slide 1",
        "objects": [
            grouped_shape("m1", "g-btn", &["glow"]),
            grouped_shape("m2", "g-btn", &["glow"]),
            shape_with_states("badge", &["shown"]),
            shape_with_states("note", &["shown"])
        ],
        "groups": [{
            "id": "g-btn",
            "interactive": true
        }],
        "triggers": [
            {
                "when": { "event": "hover_start", "object": "g-btn", "restore_on_end": true },
                "action": { "action": "change_state", "object": "badge", "state": "shown" }
            },
            {
                "when": { "event": "hover_start", "object": "m1", "restore_on_end": true },
                "action": { "action": "change_state", "object": "note", "state": "shown" }
            }
        ]
    }]));
    let mut p = started(&c);
    p.handle(&Input::HoverStart {
        object: "g-btn".into(),
    });
    assert_eq!(p.object_state("badge"), Some("shown"));
    assert_eq!(p.object_state("note"), Some("shown"));

    p.handle(&Input::HoverEnd {
        object: "g-btn".into(),
    });
    assert_eq!(p.object_state("badge"), Some("normal"));
    assert_eq!(p.object_state("note"), Some("normal"));
}

#[test]
fn m94_t2_slide_change_clears_pending_hover_restore() {
    let c = course_with_slides(json!([
        {
            "id": "s1",
            "title": "Slide 1",
            "objects": [
                shape_with_states("btn", &[]),
                shape_with_states("tip", &["shown"]),
                shape_with_states("next_btn", &[])
            ],
            "triggers": [
                {
                    "when": { "event": "hover_start", "object": "btn", "restore_on_end": true },
                    "action": { "action": "change_state", "object": "tip", "state": "shown" }
                },
                {
                    "when": { "event": "click", "object": "next_btn" },
                    "action": { "action": "jump_to_slide", "target": { "id": "s2" } }
                }
            ]
        },
        {
            "id": "s2",
            "title": "Slide 2",
            "objects": [shape_with_states("back_btn", &[])],
            "triggers": [{
                "when": { "event": "click", "object": "back_btn" },
                "action": { "action": "jump_to_slide", "target": { "id": "s1" } }
            }]
        }
    ]));
    let mut p = started(&c);
    p.handle(&Input::HoverStart {
        object: "btn".into(),
    });
    assert_eq!(p.object_state("tip"), Some("shown"));

    // Jump to s2 (revisit defaults to resume), then back to s1.
    p.handle(&Input::Click {
        object: "next_btn".into(),
    });
    p.handle(&Input::Click {
        object: "back_btn".into(),
    });
    assert_eq!(p.object_state("tip"), Some("shown"));

    // HoverEnd on s1 after returning must NOT restore the stale pre-jump state.
    p.handle(&Input::HoverEnd {
        object: "btn".into(),
    });
    assert_eq!(p.object_state("tip"), Some("shown"));
}

#[test]
fn m94_t2_close_lightbox_clears_pending_hover_restore() {
    let c = course_with_slides(json!([
        {
            "id": "s1",
            "title": "Slide 1",
            "objects": [
                shape_with_states("set_tip", &[]),
                shape_with_states("open_lb", &[]),
                shape_with_states("btn", &[]),
                shape_with_states("tip", &["shown"])
            ],
            "triggers": [
                {
                    "when": { "event": "click", "object": "set_tip" },
                    "action": { "action": "change_state", "object": "tip", "state": "shown" }
                },
                {
                    "when": { "event": "click", "object": "open_lb" },
                    "action": { "action": "lightbox_slide", "slide": "lb" }
                }
            ]
        },
        {
            "id": "lb",
            "title": "Lightbox",
            "objects": [
                shape_with_states("btn", &[]),
                shape_with_states("tip", &["shown"])
            ],
            "triggers": [{
                "when": { "event": "hover_start", "object": "btn", "restore_on_end": true },
                "action": { "action": "change_state", "object": "tip", "state": "shown" }
            }]
        }
    ]));
    let mut p = started(&c);
    p.handle(&Input::Click {
        object: "set_tip".into(),
    });
    assert_eq!(p.object_state("tip"), Some("shown"));

    p.handle(&Input::Click {
        object: "open_lb".into(),
    });
    assert_eq!(p.lightbox_slide_id(), Some("lb"));
    assert_eq!(p.object_state("tip"), Some("normal"));

    p.handle(&Input::HoverStart {
        object: "btn".into(),
    });
    assert_eq!(p.object_state("tip"), Some("shown"));

    // Close the lightbox without HoverEnd; pending lightbox restores must not leak onto s1.
    p.handle(&Input::CloseLightbox);
    assert_eq!(p.lightbox_slide_id(), None);
    assert_eq!(p.object_state("tip"), Some("shown"));

    p.handle(&Input::HoverEnd {
        object: "btn".into(),
    });
    assert_eq!(p.object_state("tip"), Some("shown"));
}
