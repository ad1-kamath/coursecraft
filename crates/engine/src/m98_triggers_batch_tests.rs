//! M98 batch `trigger.add` validation regression tests (M5).

use coursecraft_course::{Course, FEEDBACK_LAYOUTS_ID};
use serde_json::json;

use crate::{EngineError, Session};

#[test]
fn m98_m5_batch_trigger_add_rejects_question_choice_object_click() {
    let course: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "m98-m5-choice-click",
        "title": "M98 M5 Choice Click",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [{
                "id": "q1",
                "title": "Question 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "opt1",
                    "name": "Option 1",
                    "kind": { "type": "button", "label": "A" },
                    "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 48.0 }
                }],
                "question": {
                    "kind": "multiple_choice",
                    "prompt": "Pick one",
                    "choices": [
                        { "id": "c1", "text": "A", "correct": true, "object": "opt1" },
                        { "id": "c2", "text": "B", "correct": false }
                    ]
                }
            }]
        }]
    }))
    .expect("course");
    assert!(course.is_playable());

    let mut session = Session::new(course);
    let err = session
        .execute_batch(&[(
            "trigger.add".to_owned(),
            json!({
                "slide": "q1",
                "trigger": {
                    "when": { "event": "click", "object": "opt1" },
                    "action": { "action": "pause_timeline" }
                }
            }),
        )])
        .expect_err("batch trigger.add on a choice object must fail");
    assert!(matches!(err, EngineError::BatchFailed { .. }));
    assert!(session.course.slide("q1").expect("q1").triggers.is_empty());
    assert!(session.course.is_playable());
}

#[test]
fn m98_m5_batch_trigger_add_rejects_feedback_layouts_base_trigger() {
    let mut session = Session::blank("M98 M5 Feedback Layouts");
    session
        .execute("feedback_layouts.init", &json!({}))
        .expect("feedback_layouts.init");
    assert!(session.course.is_playable());

    let err = session
        .execute_batch(&[(
            "trigger.add".to_owned(),
            json!({
                "slide": FEEDBACK_LAYOUTS_ID,
                "trigger": {
                    "when": { "event": "timeline_starts" },
                    "action": { "action": "pause_timeline" }
                }
            }),
        )])
        .expect_err("batch trigger.add on feedback_layouts base must fail");
    assert!(matches!(err, EngineError::BatchFailed { .. }));
    assert!(
        session
            .course
            .feedback_layouts
            .as_ref()
            .expect("feedback_layouts")
            .triggers
            .is_empty()
    );
    assert!(session.course.is_playable());

    // Adding a trigger to a feedback layout layer remains allowed.
    session
        .execute_batch(&[(
            "trigger.add".to_owned(),
            json!({
                "slide": FEEDBACK_LAYOUTS_ID,
                "layer": "correct",
                "trigger": {
                    "when": { "event": "timeline_starts", "layer": "correct" },
                    "action": { "action": "hide_layer" }
                }
            }),
        )])
        .expect("layer trigger on feedback_layouts should succeed");
    assert!(session.course.is_playable());
}
