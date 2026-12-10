//! M88: a slide using a layout plays its parent master's and the layout's objects.

use coursecraft_course::Course;

use crate::{Input, Player};

/// Parent `p` (fading `p_text`, button `p_btn` that sets `Hit`), layout `l` under it
/// (fading `l_text`). `s1` uses the layout.
fn course(layout_hides_parent: bool, slide_hides: bool) -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m88-layouts",
        "title": "Layouts",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [{ "name": "Hit", "value": false }],
        "masters": [
            {
                "id": "p", "title": "Parent", "duration_ms": 5000,
                "objects": [
                    { "id": "p_text", "kind": { "type": "text", "text": "P" },
                      "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 40.0 },
                      "entrance": { "effect": { "type": "fade" }, "duration_ms": 500, "easing": "linear" } },
                    { "id": "p_btn", "kind": { "type": "button", "label": "Go" },
                      "frame": { "x": 0.0, "y": 100.0, "w": 100.0, "h": 40.0 } }
                ],
                "triggers": [
                    { "when": { "event": "click", "object": "p_btn" },
                      "action": { "action": "set_variable", "variable": "Hit", "value": true } }
                ]
            },
            {
                "id": "l", "title": "Layout", "duration_ms": 5000, "master": "p",
                "hide_master_graphics": layout_hides_parent,
                "objects": [
                    { "id": "l_text", "kind": { "type": "text", "text": "L" },
                      "frame": { "x": 0.0, "y": 200.0, "w": 100.0, "h": 40.0 },
                      "entrance": { "effect": { "type": "fade" }, "duration_ms": 500, "easing": "linear" } }
                ]
            }
        ],
        "scenes": [{
            "id": "sc0", "title": "Scene",
            "slides": [{
                "id": "s1", "title": "Slide 1", "master": "l", "duration_ms": 3000,
                "hide_master_graphics": slide_hides
            }]
        }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

fn player_for(c: &Course) -> Player<'_> {
    let mut p = Player::new(c).expect("player");
    p.handle(&Input::Start);
    p
}

#[test]
fn layout_and_parent_objects_both_animate_on_the_slide() {
    let c = course(false, false);
    let played = c.for_play().into_owned();
    let mut p = player_for(&played);
    // The layout's fade is at 0 opacity at t=0 and 1 once it finished.
    let l0 = p.sample_master_object("l_text").expect("layout object");
    assert!(l0.opacity < 0.01);
    // The parent's static (non-playing) object is sampled through the layout too.
    let p0 = p.sample_master_object("p_text").expect("parent object");
    assert!(p0.opacity < 0.01);
    assert_eq!(p.next_wake_ms(), Some(0));
    p.handle(&Input::Tick { ms: 600 });
    assert!((p.sample_master_object("l_text").expect("l").opacity - 1.0).abs() < 0.01);
    assert!((p.sample_master_object("p_text").expect("p").opacity - 1.0).abs() < 0.01);
}

#[test]
fn parent_button_and_trigger_play_through_the_layout() {
    let c = course(false, false);
    let played = c.for_play().into_owned();
    let mut p = player_for(&played);
    p.handle(&Input::Click {
        object: "p_btn".into(),
    });
    assert_eq!(
        p.variable("Hit"),
        Some(&coursecraft_course::Value::Bool(true))
    );
}

#[test]
fn layout_hide_flag_drops_the_parent_objects_and_clicks() {
    let c = course(true, false);
    let played = c.for_play().into_owned();
    let mut p = player_for(&played);
    assert!(p.sample_master_object("l_text").is_some());
    assert!(p.sample_master_object("p_text").is_none());
    // The parent's button never reached the slide, and its click trigger went with it.
    p.handle(&Input::Click {
        object: "p_btn".into(),
    });
    assert_eq!(
        p.variable("Hit"),
        Some(&coursecraft_course::Value::Bool(false))
    );
}

#[test]
fn slide_hide_flag_drops_layout_and_parent_objects() {
    let c = course(false, true);
    let played = c.for_play().into_owned();
    let p = player_for(&played);
    assert!(p.sample_master_object("l_text").is_none());
    assert!(p.sample_master_object("p_text").is_none());
}

#[test]
fn fixa_a_layout_placeholder_does_not_shadow_a_parent_object_of_the_same_id() {
    let mut c = course(false, false);
    let placeholder: coursecraft_course::Object = serde_json::from_value(serde_json::json!({
        "id": "p_text", "placeholder": "text",
        "kind": { "type": "text", "text": "" },
        "frame": { "x": 0.0, "y": 300.0, "w": 100.0, "h": 40.0 }
    }))
    .expect("placeholder");
    c.masters[1].objects.push(placeholder);
    let played = c.for_play().into_owned();
    let mut p = player_for(&played);
    p.handle(&Input::Tick { ms: 1000 });
    assert!(p.sample_master_object("p_text").is_some());
}
