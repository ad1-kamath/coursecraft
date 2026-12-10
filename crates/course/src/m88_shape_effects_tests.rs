//! Reflection and soft edge on shapes and buttons: save and load, caps, validation (M88 T4).

use crate::{Course, ObjectKind, Reflection};
use serde_json::{Value, json};

fn course_with(kind: Value) -> Course {
    let text = json!({
        "schema_version": 1, "id": "c-m88", "title": "M88",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "s1", "title": "Scene", "slides": [{
            "id": "slide1", "title": "Slide", "background": "#FFFFFF", "duration_ms": 3000,
            "objects": [{ "id": "o", "kind": kind, "frame": { "x": 0, "y": 0, "w": 100, "h": 50 } }]
        }] }]
    });
    Course::from_json(&text.to_string()).expect("loads")
}

fn effects_of(course: &Course) -> (Option<Reflection>, Option<f32>) {
    match &course
        .slide("slide1")
        .expect("slide")
        .object("o")
        .expect("o")
        .0
        .kind
    {
        ObjectKind::Shape {
            reflection,
            soft_edge,
            ..
        }
        | ObjectKind::Button {
            reflection,
            soft_edge,
            ..
        } => (reflection.clone(), *soft_edge),
        _ => (None, None),
    }
}

fn kinds() -> [Value; 2] {
    [
        json!({ "type": "shape", "shape": "ellipse", "fill": "#336699" }),
        json!({ "type": "button", "label": "Go" }),
    ]
}

#[test]
fn round_trip_and_omitted_when_unset() {
    for kind in kinds() {
        let plain = course_with(kind.clone());
        let saved = plain.to_json().expect("saves");
        assert!(!saved.contains("reflection") && !saved.contains("soft_edge"));
        let mut styled_kind = kind;
        styled_kind["reflection"] = json!({ "size": 0.4, "opacity": 0.7, "gap": 6, "blur": 2 });
        styled_kind["soft_edge"] = json!(15);
        let styled = course_with(styled_kind);
        let reloaded = Course::from_json(&styled.to_json().expect("saves")).expect("reloads");
        assert_eq!(reloaded, styled);
        let (reflection, soft) = effects_of(&reloaded);
        assert_eq!(soft, Some(15.0));
        assert!((reflection.expect("reflection").size - 0.4).abs() < 1e-6);
    }
}

#[test]
fn hostile_values_are_capped_when_loaded() {
    for kind in kinds() {
        let mut hostile = kind;
        hostile["reflection"] =
            json!({ "size": 9000.0, "opacity": -9.0, "gap": 1.0e30, "blur": 1.0e30 });
        hostile["soft_edge"] = json!(1.0e30);
        let course = course_with(hostile);
        let (reflection, soft) = effects_of(&course);
        let r = reflection.expect("reflection");
        assert_eq!((r.size, r.opacity, r.gap, r.blur), (1.0, 0.0, 200.0, 50.0));
        assert_eq!(soft, Some(200.0));
        assert!(course.first_error().is_none());
    }
}

#[test]
fn validation_rejects_values_set_outside_the_range_in_code() {
    for kind in kinds() {
        let mut course = course_with(kind);
        let object = &mut course.scenes[0].slides[0].objects[0];
        if let ObjectKind::Shape {
            reflection,
            soft_edge,
            ..
        }
        | ObjectKind::Button {
            reflection,
            soft_edge,
            ..
        } = &mut object.kind
        {
            *reflection = Some(Reflection {
                size: 5.0,
                ..Reflection::default()
            });
            *soft_edge = Some(f32::NAN);
        }
        assert!(course.first_error().is_some());
    }
}
