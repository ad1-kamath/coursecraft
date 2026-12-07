//! Free question layout: model fields, the shared layout function, validation.

use serde_json::{Value, json};

use crate::question_layout::{indicator_rect, question_layout};
use crate::{Course, Severity};

fn course_with(question_patch: impl FnOnce(&mut Value), objects: Value) -> Course {
    let mut question = json!({
        "kind": "multiple_choice",
        "prompt": "Which one?",
        "choices": [
            { "id": "a", "text": "Alpha", "correct": true },
            { "id": "b", "text": "Beta" },
            { "id": "c", "text": "Gamma" }
        ]
    });
    question_patch(&mut question);
    let json = json!({
        "schema_version": 1, "id": "ql", "title": "Layout",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "s1", "title": "Scene", "slides": [{
            "id": "slide1", "title": "Slide", "duration_ms": 5000,
            "objects": objects,
            "question": question
        }] }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

fn text_obj(id: &str) -> Value {
    json!({
        "id": id, "name": id,
        "kind": { "type": "text", "text": "Hi" },
        "frame": { "x": 100, "y": 300, "w": 400, "h": 60 }
    })
}

fn messages(c: &Course, severity: Severity) -> Vec<String> {
    c.validate()
        .into_iter()
        .filter(|i| i.severity == severity)
        .map(|i| i.message)
        .collect()
}

fn authored(_c: &Course) -> Vec<String> {
    ["a", "b", "c"].iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn new_fields_are_omitted_when_unset_and_round_trip() {
    let c = course_with(|_| {}, json!([]));
    let raw = c.to_json().expect("json");
    for key in ["prompt_frame", "\"frame\"", "\"object\""] {
        assert!(!raw.contains(key), "{key} omitted when unset");
    }
    let c = course_with(
        |q| {
            q["prompt_frame"] = json!({ "x": 1, "y": 2, "w": 3, "h": 4 });
            q["choices"][0]["frame"] = json!({ "x": 5, "y": 6, "w": 7, "h": 8 });
        },
        json!([]),
    );
    let again = Course::from_json(&c.to_json().expect("json")).expect("parse");
    assert_eq!(c, again);
}

#[test]
fn the_automatic_layout_equals_the_original_values() {
    let c = course_with(|_| {}, json!([]));
    let slide = c.slide("slide1").expect("slide");
    let layout = question_layout(slide, 1280.0, 720.0, &authored(&c)).expect("layout");
    assert_eq!((layout.prompt.x, layout.prompt.y), (80.0, 60.0));
    assert_eq!((layout.prompt.w, layout.prompt.h), (1120.0, 80.0));
    assert_eq!(layout.choices.len(), 3);
    for (i, slot) in layout.choices.iter().enumerate() {
        assert!(!slot.placed);
        assert_eq!(
            (slot.rect.x, slot.rect.y, slot.rect.w, slot.rect.h),
            (80.0, 160.0 + 72.0 * i as f32, 900.0, 56.0)
        );
        assert_eq!(slot.indicator, indicator_rect(slot.rect));
        assert_eq!(slot.indicator.w, 20.0);
    }
}

#[test]
fn placed_rows_use_their_frame_or_object_and_leave_the_others_in_place() {
    let c = course_with(
        |q| {
            q["choices"][0]["frame"] = json!({ "x": 600, "y": 400, "w": 300, "h": 50 });
            q["choices"][1]["object"] = json!("t1");
            q["prompt_frame"] = json!({ "x": 10, "y": 20, "w": 500, "h": 60 });
        },
        json!([text_obj("t1")]),
    );
    let slide = c.slide("slide1").expect("slide");
    let layout = question_layout(slide, 1280.0, 720.0, &authored(&c)).expect("layout");
    assert_eq!(layout.prompt.x, 10.0);
    assert!(layout.choices[0].placed);
    assert_eq!(layout.choices[0].rect.x, 600.0);
    assert_eq!(layout.choices[1].rect.y, 300.0);
    assert_eq!(layout.choices[1].object.as_deref(), Some("t1"));
    // The third row keeps the slot of its position, as if nothing had moved.
    assert!(!layout.choices[2].placed);
    assert_eq!(layout.choices[2].rect.y, 160.0 + 72.0 * 2.0);
}

#[test]
fn a_shuffled_order_moves_only_the_automatic_slots() {
    let c = course_with(
        |q| q["choices"][0]["frame"] = json!({ "x": 600, "y": 400, "w": 300, "h": 50 }),
        json!([]),
    );
    let slide = c.slide("slide1").expect("slide");
    let order: Vec<String> = ["c", "a", "b"].iter().map(|s| (*s).to_owned()).collect();
    let layout = question_layout(slide, 1280.0, 720.0, &order).expect("layout");
    let by = |id: &str| {
        layout
            .choices
            .iter()
            .find(|s| s.id == id)
            .expect("slot")
            .rect
    };
    assert_eq!(by("a").x, 600.0);
    assert_eq!(by("c").y, 160.0);
    assert_eq!(by("b").y, 160.0 + 72.0 * 2.0);
}

#[test]
fn a_bad_frame_falls_back_to_the_automatic_slot() {
    let mut c = course_with(|_| {}, json!([]));
    if let Some(q) = c.slide_mut("slide1").and_then(|s| s.question.as_mut()) {
        q.choices[0].frame = Some(crate::Rect {
            x: f32::NAN,
            y: 0.0,
            w: 10.0,
            h: 10.0,
        });
    }
    let slide = c.slide("slide1").expect("slide");
    let layout = question_layout(slide, 1280.0, 720.0, &authored(&c)).expect("layout");
    assert!(!layout.choices[0].placed);
    assert_eq!(layout.choices[0].rect.y, 160.0);
}

#[test]
fn valid_layouts_pass_and_each_rule_errors_with_a_plain_message() {
    let ok = course_with(
        |q| {
            q["choices"][0]["frame"] = json!({ "x": 600, "y": 400, "w": 300, "h": 50 });
            q["choices"][1]["object"] = json!("t1");
        },
        json!([text_obj("t1")]),
    );
    assert!(messages(&ok, Severity::Error).is_empty());

    let shape = json!({
        "id": "sh", "name": "sh",
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
        "frame": { "x": 0, "y": 0, "w": 10, "h": 10 }
    });
    let cases: Vec<(Course, &str)> = vec![
        (
            course_with(|q| q["choices"][0]["object"] = json!("nope"), json!([])),
            "base-layer object",
        ),
        (
            course_with(|q| q["choices"][0]["object"] = json!("sh"), json!([shape])),
            "text or button",
        ),
        (
            course_with(
                |q| {
                    q["choices"][0]["object"] = json!("t1");
                    q["choices"][1]["object"] = json!("t1");
                },
                json!([text_obj("t1")]),
            ),
            "more than one choice",
        ),
        (
            course_with(
                |q| {
                    q["choices"][0]["object"] = json!("t1");
                    q["prompt_object"] = json!("t1");
                },
                json!([text_obj("t1")]),
            ),
            "prompt object",
        ),
        (
            course_with(
                |q| q["choices"][0]["frame"] = json!({ "x": 0, "y": 0, "w": 0, "h": 10 }),
                json!([]),
            ),
            "frame must be finite",
        ),
        (
            course_with(
                |q| q["prompt_frame"] = json!({ "x": 1e9, "y": 0, "w": 10, "h": 10 }),
                json!([]),
            ),
            "prompt_frame must be finite",
        ),
        (
            course_with(
                |q| {
                    q["kind"] = json!("fill_in");
                    q["choices"] = json!([]);
                    q["accepted"] = json!(["x"]);
                    q["prompt_frame"] = json!({ "x": 0, "y": 0, "w": 10, "h": 10 });
                },
                json!([]),
            ),
            "only apply to",
        ),
    ];
    for (course, needle) in cases {
        let errs = messages(&course, Severity::Error);
        assert!(
            errs.iter().any(|m| m.contains(needle)),
            "expected an error containing {needle:?}, got {errs:?}"
        );
    }
}

#[test]
fn a_choice_object_with_its_own_click_trigger_or_drag_is_an_error() {
    let mut c = course_with(
        |q| q["choices"][0]["object"] = json!("t1"),
        json!([text_obj("t1")]),
    );
    let trigger: crate::Trigger = serde_json::from_value(json!({
        "when": { "event": "click", "object": "t1" },
        "action": { "action": "jump_to_slide", "target": "next" }
    }))
    .expect("trigger");
    if let Some(slide) = c.slide_mut("slide1") {
        slide.triggers.push(trigger);
    }
    assert!(
        messages(&c, Severity::Error)
            .iter()
            .any(|m| m.contains("click trigger"))
    );
}

#[test]
fn overlapping_or_off_slide_choices_warn() {
    let c = course_with(
        |q| {
            q["choices"][0]["frame"] = json!({ "x": 80, "y": 160, "w": 300, "h": 56 });
            q["choices"][1]["frame"] = json!({ "x": 200, "y": 170, "w": 300, "h": 56 });
            q["choices"][2]["frame"] = json!({ "x": 1200, "y": 500, "w": 300, "h": 56 });
        },
        json!([]),
    );
    let warns = messages(&c, Severity::Warning);
    assert!(warns.iter().any(|m| m.contains("overlap")), "{warns:?}");
    assert!(
        warns.iter().any(|m| m.contains("inside the slide")),
        "{warns:?}"
    );
    assert!(messages(&c, Severity::Error).is_empty());
}
