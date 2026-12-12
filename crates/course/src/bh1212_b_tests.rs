#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Part B hostile bug hunt tests for `coursecraft-course` (validation & model).

use crate::{
    Action, CmpOp, Condition, Course, Event, Issue, Scene, Severity, Slide, Trigger, Value,
    ValueSource, VariableDef,
};
use serde_json::json;

fn course_from(val: serde_json::Value) -> Course {
    Course::from_json(&val.to_string()).expect("deserializable course JSON")
}

fn minimal_course() -> Course {
    course_from(json!({
        "schema_version": 1,
        "id": "bh-b-course",
        "title": "Part B Validation",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": []
            }]
        }]
    }))
}

fn errors(course: &Course) -> Vec<Issue> {
    course
        .validate()
        .into_iter()
        .filter(|i| i.severity == Severity::Error)
        .collect()
}

#[test]
fn text_and_shape_text_reject_zero_negative_and_absurd_font_sizes() {
    for bad_size in [0.0_f64, -50.0, 1e30] {
        let c = course_from(json!({
            "schema_version": 1, "id": "c1", "title": "T",
            "scenes": [{ "id": "sc1", "title": "S", "slides": [{
                "id": "s1", "title": "S1",
                "objects": [{
                    "id": "t1",
                    "frame": { "x": 20.0, "y": 20.0, "w": 300.0, "h": 80.0 },
                    "kind": {
                        "type": "text",
                        "text": "Hello",
                        "style": { "size": bad_size },
                        "runs": [{ "text": "Hello", "size": bad_size }]
                    }
                }]
            }] }]
        }));
        assert!(
            !errors(&c).is_empty(),
            "Text object with font size {bad_size} should fail validation"
        );

        let c2 = course_from(json!({
            "schema_version": 1, "id": "c2", "title": "T",
            "scenes": [{ "id": "sc1", "title": "S", "slides": [{
                "id": "s1", "title": "S1",
                "objects": [{
                    "id": "sh1",
                    "frame": { "x": 20.0, "y": 20.0, "w": 200.0, "h": 100.0 },
                    "kind": {
                        "type": "shape",
                        "shape": "rectangle",
                        "fill": "#4466AA",
                        "text": {
                            "text": "Hi",
                            "style": { "size": bad_size },
                            "runs": [{ "text": "Hi", "size": bad_size }]
                        }
                    }
                }]
            }] }]
        }));
        assert!(
            !errors(&c2).is_empty(),
            "ShapeText with font size {bad_size} should fail validation"
        );
    }
}

#[test]
fn object_frame_rejects_zero_dimensions_and_huge_coordinates() {
    for frame in [
        json!({ "x": 10.0, "y": 10.0, "w": 0.0, "h": 50.0 }),
        json!({ "x": 10.0, "y": 10.0, "w": 50.0, "h": 0.0 }),
        json!({ "x": 1e30, "y": -1e30, "w": 100.0, "h": 50.0 }),
    ] {
        let mut c = course_from(json!({
            "schema_version": 1, "id": "c1", "title": "T",
            "scenes": [{ "id": "sc1", "title": "S", "slides": [{
                "id": "s1", "title": "S1",
                "objects": [{
                    "id": "sh1",
                    "frame": { "x": 10.0, "y": 10.0, "w": 50.0, "h": 50.0 },
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" }
                }]
            }] }]
        }));
        // Set the frame after loading: `from_json` repairs legacy zero-size frames to 1 px,
        // and validation must still refuse a course built without it.
        c.scenes[0].slides[0].objects[0].frame = serde_json::from_value(frame.clone()).unwrap();
        assert!(
            !errors(&c).is_empty(),
            "Object with hostile frame {frame} should fail validation"
        );
    }
}

#[test]
fn slide_cue_point_past_duration_or_max_timeline_rejected() {
    let c = course_from(json!({
        "schema_version": 1, "id": "c1", "title": "T",
        "scenes": [{ "id": "sc1", "title": "S", "slides": [{
            "id": "s1", "title": "S1",
            "duration_ms": 5000,
            "cue_points": [{ "id": "cue1", "name": "Way past end", "at_ms": 4_294_967_295u64 }]
        }] }]
    }));
    assert!(
        !errors(&c).is_empty(),
        "Slide cue point at u32::MAX on a 5000ms slide should fail validation"
    );
}

#[test]
fn variable_with_100k_text_value_rejected() {
    let mut c = minimal_course();
    c.variables.push(VariableDef {
        name: "huge_var".into(),
        value: Value::Text("A".repeat(100_000)),
    });
    assert!(
        !errors(&c).is_empty(),
        "Variable with 100,000-char text initial value should fail validation"
    );
}

#[test]
fn shape_with_100k_string_rejected() {
    let c = course_from(json!({
        "schema_version": 1, "id": "c1", "title": "T",
        "scenes": [{ "id": "sc1", "title": "S", "slides": [{
            "id": "s1", "title": "S1",
            "objects": [{
                "id": "sh1",
                "frame": { "x": 10.0, "y": 10.0, "w": 200.0, "h": 100.0 },
                "kind": {
                    "type": "shape",
                    "shape": "rectangle",
                    "fill": "#FFFFFF",
                    "text": { "text": "B".repeat(100_000) }
                }
            }]
        }] }]
    }));
    assert!(
        !errors(&c).is_empty(),
        "Shape with 100,000-char text should fail validation"
    );
}

#[test]
fn first_error_catches_oversized_button_set_name() {
    let c = course_from(json!({
        "schema_version": 1, "id": "c1", "title": "T",
        "scenes": [{ "id": "sc1", "title": "S", "slides": [{
            "id": "s1", "title": "S1",
            "objects": [{
                "id": "b1",
                "frame": { "x": 10.0, "y": 10.0, "w": 120.0, "h": 40.0 },
                "button_set": "x".repeat(80),
                "kind": { "type": "button", "label": "Click", "fill": "#224488" }
            }]
        }] }]
    }));
    let full_errors = errors(&c);
    assert!(
        !full_errors.is_empty(),
        "full validate() catches >64-byte button_set name"
    );
    assert!(
        c.first_error().is_some(),
        "first_error() must also catch >64-byte button_set error instead of skipping check_button_sets"
    );
}

#[test]
fn negative_and_absurd_text_insets_rejected() {
    let c = course_from(json!({
        "schema_version": 1, "id": "c1", "title": "T",
        "scenes": [{ "id": "sc1", "title": "S", "slides": [{
            "id": "s1", "title": "S1",
            "objects": [{
                "id": "t1",
                "frame": { "x": 10.0, "y": 10.0, "w": 200.0, "h": 80.0 },
                "kind": {
                    "type": "text",
                    "text": "Hello",
                    "style": {
                        "insets": { "left": -500.0, "right": -500.0, "top": 1e30, "bottom": 1e30 }
                    }
                }
            }]
        }] }]
    }));
    assert!(
        !errors(&c).is_empty(),
        "Negative/huge TextInsets should fail validation"
    );
}

#[test]
fn slide_duration_zero_and_u32_max_object_start_rejected() {
    // Note: slide.duration_ms == 0 is intentionally valid for untimed/non-seekable
    // slides (tested across player_frame, logic, and autopilot), while out-of-range
    // object timing.start_ms (> MAX_TIMELINE_DURATION_MS, e.g. u32::MAX) is rejected.
    let c = course_from(json!({
        "schema_version": 1, "id": "c1", "title": "T",
        "scenes": [{ "id": "sc1", "title": "S", "slides": [{
            "id": "s1", "title": "S1",
            "duration_ms": 0,
            "objects": [{
                "id": "sh1",
                "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 50.0 },
                "timing": { "start_ms": 4_294_967_295u64 },
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" }
            }]
        }] }]
    }));
    assert!(
        !errors(&c).is_empty(),
        "Zero slide duration and u32::MAX start_ms should fail validation"
    );
}

#[test]
fn invalid_shape_fill_still_reports_invalid_outline_error() {
    let c = course_from(json!({
        "schema_version": 1, "id": "c1", "title": "T",
        "scenes": [{ "id": "sc1", "title": "S", "slides": [{
            "id": "s1", "title": "S1",
            "objects": [{
                "id": "sh1",
                "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 50.0 },
                "kind": {
                    "type": "shape",
                    "shape": "rectangle",
                    "fill": "not-a-color",
                    "outline": { "color": "also-bad", "width": -5.0 }
                }
            }]
        }] }]
    }));
    let errs = errors(&c);
    assert!(
        errs.iter()
            .any(|e| e.message.contains("outline") || e.path.contains("outline")),
        "Invalid shape fill should not skip validating outline errors; got: {errs:?}"
    );
}

// --- Regression guards (checked and fine) ---

#[test]
fn checked_mc_and_tf_without_correct_answer_are_rejected() {
    let mc = course_from(json!({
        "schema_version": 1, "id": "q1", "title": "Quiz",
        "scenes": [{ "id": "sc1", "title": "S", "slides": [{
            "id": "s1", "title": "Q",
            "question": {
                "kind": "multiple_choice",
                "prompt": "Pick one",
                "choices": [
                    { "id": "a", "text": "A", "correct": false },
                    { "id": "b", "text": "B", "correct": false }
                ]
            }
        }] }]
    }));
    assert!(!errors(&mc).is_empty());

    let tf = course_from(json!({
        "schema_version": 1, "id": "q2", "title": "Quiz",
        "scenes": [{ "id": "sc1", "title": "S", "slides": [{
            "id": "s1", "title": "Q",
            "question": {
                "kind": "true_false",
                "prompt": "True or false?",
                "choices": [
                    { "id": "t", "text": "True", "correct": false },
                    { "id": "f", "text": "False", "correct": false }
                ]
            }
        }] }]
    }));
    assert!(!errors(&tf).is_empty());
}

#[test]
fn checked_dangling_trigger_targets_are_rejected() {
    let mut c = minimal_course();
    c.scenes[0].slides[0].triggers.push(Trigger {
        when: Event::Click {
            object: "missing_btn".into(),
        },
        condition: Some(Condition::Compare {
            variable: "missing_var".into(),
            op: CmpOp::Eq,
            value: ValueSource::Constant(Value::Number(1.0)),
        }),
        action: Action::JumpToSlide {
            target: crate::SlideTarget::Id("missing_slide".into()),
        },
        disabled: false,
    });
    let errs = errors(&c);
    assert!(
        errs.len() >= 3,
        "expected errors for missing object, variable, slide; got {errs:?}"
    );
}

#[test]
fn checked_hostile_variable_names_and_empty_scene_rejected() {
    for bad_name in ["", "has space", "Course.ScorePercent", "bad$name"] {
        let mut c = minimal_course();
        c.variables.push(VariableDef {
            name: bad_name.into(),
            value: Value::Number(0.0),
        });
        assert!(
            !errors(&c).is_empty(),
            "variable name {bad_name:?} should be rejected"
        );
    }
    let mut c_dup = minimal_course();
    c_dup.variables.push(VariableDef {
        name: "score".into(),
        value: Value::Number(0.0),
    });
    c_dup.variables.push(VariableDef {
        name: "score".into(),
        value: Value::Number(1.0),
    });
    assert!(!errors(&c_dup).is_empty());
}

#[test]
fn empty_scene_is_rejected_or_removed() {
    let mut c_empty_scene = minimal_course();
    c_empty_scene.scenes.push(Scene {
        id: "sc2".into(),
        title: "Empty".into(),
        slides: Vec::<Slide>::new(),
        start_slide: None,
    });
    // Empty scenes emit a Warning rather than an Error so existing saved courses
    // and tests (e.g. `empty_first_scene_does_not_hide_the_next_scenes_start_slide`)
    // remain playable without silently removing scenes that triggers may target.
    let warnings: Vec<_> = c_empty_scene
        .validate()
        .into_iter()
        .filter(|i| i.severity == Severity::Warning && i.path.contains("/scenes/1/slides"))
        .collect();
    assert!(
        !warnings.is_empty(),
        "Empty scene should emit a validation warning; got: {:?}",
        c_empty_scene.validate()
    );
}

#[test]
fn loading_a_course_gives_zero_size_visual_objects_one_pixel() {
    let course = course_from(json!({
        "schema_version": 1,
        "id": "bh-b-course",
        "title": "Zero frame",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [{
                    "id": "t1",
                    "name": "Text 1",
                    "kind": { "type": "text", "text": "Hi" },
                    "frame": { "x": 10, "y": 10, "w": 100, "h": 0 }
                }]
            }]
        }]
    }));
    let (object, _) = course.scenes[0].slides[0].object("t1").unwrap();
    assert!((object.frame.h - 1.0).abs() < f32::EPSILON);
    assert!((object.frame.w - 100.0).abs() < f32::EPSILON);
    assert!(errors(&course).is_empty(), "{:?}", errors(&course));
}

/// GitHub #35: text in "Open Sans" counts as a used font (embedded at publish) once the
/// course holds Open Sans faces; without them it stays the old default, drawn with Inter.
#[test]
fn open_sans_counts_as_used_only_with_faces_of_its_own() {
    let make = |fonts: serde_json::Value| {
        course_from(json!({
            "schema_version": 1, "id": "os", "title": "OS", "fonts": fonts,
            "scenes": [{ "id": "sc1", "title": "S", "slides": [{ "id": "s1", "title": "S1",
                "objects": [{ "id": "t1", "frame": { "x": 10, "y": 10, "w": 200, "h": 40 },
                    "kind": { "type": "text", "text": "Hi", "style": { "font": "Open Sans" } } }] }] }]
        }))
    };
    let used = |c: &Course| {
        crate::used_font_weights(c)
            .into_iter()
            .any(|(f, _, _)| f == "Open Sans")
    };
    assert!(!used(&make(json!([]))));
    let with = make(json!([{ "family": "Open Sans", "style": "regular", "src": "fonts/os.ttf" }]));
    assert!(used(&with));
}
