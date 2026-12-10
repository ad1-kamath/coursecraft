//! The button border: save and load, omission, validation and per-state overrides (M88 T6).

use crate::{Course, ObjectKind, Outline};
use serde_json::{Value, json};

fn course_json(kind: &Value, states: &Value) -> String {
    json!({
        "schema_version": 1, "id": "c-m88", "title": "M88",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "s1", "title": "Scene", "slides": [{
            "id": "slide1", "title": "Slide", "background": "#FFFFFF", "duration_ms": 3000,
            "objects": [{ "id": "o", "kind": kind, "states": states,
                "frame": { "x": 0, "y": 0, "w": 100, "h": 50 } }]
        }] }]
    })
    .to_string()
}

fn border_of(course: &Course) -> Option<Outline> {
    match &course.slide("slide1")?.object("o")?.0.kind {
        ObjectKind::Button { outline, .. } => outline.clone(),
        _ => None,
    }
}

#[test]
fn round_trip_and_omitted_when_unset() {
    let plain = json!({ "type": "button", "label": "Go" });
    let course = Course::from_json(&course_json(&plain, &json!([]))).expect("loads");
    assert!(border_of(&course).is_none());
    assert!(!course.to_json().expect("json").contains("outline"));

    let mut kind = plain;
    kind["outline"] = json!({ "color": "#112233", "width": 3, "dash": "dash", "join": "round" });
    let course = Course::from_json(&course_json(&kind, &json!([]))).expect("loads");
    let outline = border_of(&course).expect("outline");
    assert_eq!(outline.width, 3.0);
    let again = Course::from_json(&course.to_json().expect("json")).expect("reloads");
    assert_eq!(border_of(&again), Some(outline));
}

#[test]
fn a_bad_colour_or_width_is_a_validation_error() {
    for outline in [
        json!({ "color": "red", "width": 2 }),
        json!({ "color": "#000000", "width": 99 }),
        json!({ "color": "#000000", "width": -1 }),
    ] {
        let kind = json!({ "type": "button", "label": "Go", "outline": outline });
        let course = Course::from_json(&course_json(&kind, &json!([]))).expect("loads");
        assert!(course.first_error().is_some(), "{outline}");
    }
}

#[test]
fn a_state_keeps_its_own_outline_and_clear_flag() {
    let kind = json!({ "type": "button", "label": "Go",
        "outline": { "color": "#000000", "width": 2 } });
    let states = json!([
        { "name": "hover", "outline": { "color": "#FF0000", "width": 4 } },
        { "name": "visited", "clear_outline": true }
    ]);
    let course = Course::from_json(&course_json(&kind, &states)).expect("loads");
    assert!(course.first_error().is_none());
    let object = &course
        .slide("slide1")
        .expect("slide")
        .object("o")
        .expect("o")
        .0;
    assert!(object.states[0].outline.is_some());
    assert!(object.states[1].clear_outline);
}
