//! M98: Validation regression tests for layer `hidden_base_objects` caps (L6)
//! and missing connector glue targets (H2).

use crate::{
    Course, Issue, MAX_HIDDEN_BASE_OBJECT_ID_BYTES, MAX_HIDDEN_BASE_OBJECTS, Severity,
    is_missing_slide_reference_issue,
};
use serde_json::json;

fn base_course_with_layer(hidden_base_objects: Vec<String>) -> Course {
    let raw = json!({
        "schema_version": 1,
        "id": "m98-layer-val",
        "title": "M98 Layer Validation",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "base1",
                    "kind": { "type": "text", "text": "Base" },
                    "frame": { "x": 40.0, "y": 40.0, "w": 120.0, "h": 40.0 }
                }],
                "layers": [{
                    "id": "l1",
                    "name": "Layer 1",
                    "duration_ms": 5000,
                    "hidden_base_objects": hidden_base_objects
                }]
            }]
        }]
    })
    .to_string();
    Course::from_json(&raw).expect("valid course json")
}

#[test]
fn m98_l6_validation_caps_hidden_base_objects_count_and_entry_length() {
    // 500 valid entries -> playable.
    let valid_500 = vec!["base1".to_owned(); MAX_HIDDEN_BASE_OBJECTS];
    let ok_course = base_course_with_layer(valid_500);
    assert!(ok_course.is_playable());

    // 501 entries -> validation error and !is_playable(), without 501 per-entry warnings.
    let over_count = (0..=MAX_HIDDEN_BASE_OBJECTS)
        .map(|i| format!("missing_{i}"))
        .collect();
    let over_course = base_course_with_layer(over_count);
    assert!(!over_course.is_playable());
    let issues = over_course.validate();
    let hbo_errors: Vec<_> = issues
        .iter()
        .filter(|i| i.severity == Severity::Error && i.path.contains("hidden_base_objects"))
        .collect();
    assert_eq!(hbo_errors.len(), 1);
    assert!(
        !issues
            .iter()
            .any(|i| i.severity == Severity::Warning && i.path.contains("hidden_base_objects")),
        "count-cap error should skip per-entry unknown-id warnings"
    );

    // >4096-byte entry -> validation error and !is_playable().
    let too_long = vec!["a".repeat(MAX_HIDDEN_BASE_OBJECT_ID_BYTES + 1)];
    let long_course = base_course_with_layer(too_long);
    assert!(!long_course.is_playable());
    assert!(long_course.validate().iter().any(|i| {
        i.severity == Severity::Error
            && i.path.contains("hidden_base_objects")
            && i.message.contains("exceeds")
    }));

    // Empty / whitespace entry -> validation error and !is_playable().
    let empty_course = base_course_with_layer(vec!["   ".to_owned()]);
    assert!(!empty_course.is_playable());
    assert!(empty_course.validate().iter().any(|i| {
        i.severity == Severity::Error
            && i.path.contains("hidden_base_objects")
            && i.message.contains("empty")
    }));
}

#[test]
fn m98_h2_validation_warns_on_missing_connector_glue_target() {
    let raw = json!({
        "schema_version": 1,
        "id": "m98-glue-val",
        "title": "M98 Glue Validation",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "base1",
                    "kind": { "type": "text", "text": "Base" },
                    "frame": { "x": 40.0, "y": 40.0, "w": 120.0, "h": 40.0 }
                }],
                "layers": [{
                    "id": "l1",
                    "name": "Layer 1",
                    "duration_ms": 5000,
                    "objects": [{
                        "id": "conn1",
                        "name": "Connector",
                        "kind": {
                            "type": "path",
                            "points": [{ "x": 0.0, "y": 0.0 }, { "x": 1.0, "y": 1.0 }],
                            "connector": "straight",
                            "start_glue": { "object": "missing_start", "site": 1 },
                            "end_glue": { "object": "missing_end", "site": 3 },
                            "outline": { "color": "#111827", "width": 2.0 }
                        },
                        "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 60.0 }
                    }]
                }]
            }]
        }]
    })
    .to_string();
    let course = Course::from_json(&raw).expect("valid course json");

    assert!(course.is_playable());
    let issues = course.validate();
    assert!(issues.iter().any(|i| {
        i.severity == Severity::Warning
            && i.path.ends_with("kind/path/start_glue/object")
            && i.message.contains("glue target")
    }));
    assert!(issues.iter().any(|i| {
        i.severity == Severity::Warning
            && i.path.ends_with("kind/path/end_glue/object")
            && i.message.contains("glue target")
    }));
}

#[test]
fn m98_m11_missing_slide_reference_issue_matcher_is_strict() {
    let err = |message: &str| Issue {
        severity: Severity::Error,
        path: "/scenes/0/slides/0/layers/0/triggers/0".to_owned(),
        message: message.to_owned(),
        font: None,
        objects: Vec::new(),
    };
    assert!(is_missing_slide_reference_issue(&err(
        r#"object "btn1" is not on slide "s1""#
    )));
    assert!(is_missing_slide_reference_issue(&err(
        r#"layer "l2" is not on slide "s1""#
    )));
    assert!(is_missing_slide_reference_issue(&err(
        r#"target "base1" is not on slide "s2""#
    )));
    assert!(is_missing_slide_reference_issue(&err(
        r#"cue "c1" is not defined on this timeline"#
    )));
    assert!(is_missing_slide_reference_issue(&err(
        r#"variable "Timer.t1.Remaining" does not exist"#
    )));

    // Non-timer variables and spoofed object/layer/target errors must not match.
    assert!(!is_missing_slide_reference_issue(&err(
        r#"variable "Timer.bogus" does not exist"#
    )));
    assert!(!is_missing_slide_reference_issue(&err(
        r#"variable "Timer..Remaining" does not exist"#
    )));
    assert!(!is_missing_slide_reference_issue(&err(
        r#"object "x is not on slide y" is not a media object"#
    )));
    assert!(!is_missing_slide_reference_issue(&err(
        r#"object "x\" is not on slide \"y" is not a video"#
    )));
    assert!(!is_missing_slide_reference_issue(&Issue {
        severity: Severity::Warning,
        path: "/scenes/0/slides/0/layers/0/triggers/0".to_owned(),
        message: r#"object "btn1" is not on slide "s1""#.to_owned(),
        font: None,
        objects: Vec::new(),
    }));
}
