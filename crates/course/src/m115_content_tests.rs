//! M115: what the checks and Find say.

#![allow(clippy::unwrap_used)]

use crate::{Course, contrast_passes, contrast_ratio, parse_color};

fn course(slide: serde_json::Value) -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1, "id": "c", "title": "C",
            "scenes": [{ "id": "sc", "title": "S", "slides": [slide] }]
        })
        .to_string(),
    )
    .unwrap()
}

#[test]
fn an_unnamed_text_box_is_called_a_text_box() {
    let course = course(serde_json::json!({
        "id": "s1", "title": "One",
        "objects": [{ "id": "text1", "kind": { "type": "text", "text": "Hello" },
            "frame": { "x": 0, "y": 0, "w": 100, "h": 40 } }]
    }));
    let places: Vec<String> = crate::course_strings(&course)
        .into_iter()
        .map(|item| item.label)
        .collect();
    assert!(
        places.iter().any(|p| p == "Slide 1 › Text box › Text"),
        "{places:?}"
    );
}

#[test]
fn the_feedback_layer_of_a_choice_is_shown_by_the_question() {
    let course = course(serde_json::json!({
        "id": "s1", "title": "One",
        "layers": [{ "id": "foot", "name": "Foot" }, { "id": "spare", "name": "Spare" }],
        "question": { "kind": "multiple_choice", "prompt": "?", "choices": [
            { "id": "a", "text": "A", "correct": true, "feedback_layer": "foot" },
            { "id": "b", "text": "B" }
        ] }
    }));
    let messages: Vec<String> = course.validate().into_iter().map(|i| i.message).collect();
    assert!(
        !messages
            .iter()
            .any(|m| m.contains("\"Foot\" is never shown"))
    );
    assert!(
        messages
            .iter()
            .any(|m| m.contains("\"Spare\" is never shown"))
    );
}

#[test]
fn the_example_courses_pass_their_own_checks() {
    let safety =
        Course::from_json(include_str!("../../../examples/safety-basics/course.json")).unwrap();
    assert!(
        !safety
            .audit()
            .findings
            .iter()
            .any(|f| f.message.contains("can't answer this hotspot"))
    );
    let tour =
        Course::from_json(include_str!("../../../examples/feature-tour/course.json")).unwrap();
    for id in ["card-layers", "card-states", "card-variables"] {
        let object = tour
            .slides()
            .flat_map(|s| &s.objects)
            .find(|o| o.id == id)
            .unwrap();
        let hover = object.states.iter().find(|s| s.name == "hover").unwrap();
        let ratio = contrast_ratio(
            parse_color(hover.fill.as_ref().unwrap()).unwrap(),
            parse_color(&hover.text_style.as_ref().unwrap().color).unwrap(),
        );
        assert!(contrast_passes(ratio, false), "{id}: {ratio}");
    }
}
