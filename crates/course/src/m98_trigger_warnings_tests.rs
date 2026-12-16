//! M98 trigger validation warning regression tests (M4).

use crate::{Course, Severity};

#[test]
fn m98_m4_validation_warns_for_unfit_dropped_on_marker_and_media_events() {
    let unfit_course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m98-m4-unfit",
        "title": "M98 M4 Unfit",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "box1",
                        "name": "Box 1",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 80.0 }
                    },
                    {
                        "id": "box2",
                        "name": "Box 2",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#16A34A" },
                        "frame": { "x": 300.0, "y": 100.0, "w": 120.0, "h": 80.0 }
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "dropped_on", "object": "box1", "target": "box2" },
                        "action": { "action": "pause_timeline" }
                    },
                    {
                        "when": { "event": "marker_opened", "object": "box1" },
                        "action": { "action": "pause_timeline" }
                    },
                    {
                        "when": { "event": "marker_closed", "object": "box1" },
                        "action": { "action": "pause_timeline" }
                    },
                    {
                        "when": { "event": "media_ends", "object": "box1" },
                        "action": { "action": "pause_timeline" }
                    }
                ]
            }]
        }]
    }))
    .expect("course");

    assert!(unfit_course.is_playable());
    let issues = unfit_course.validate();
    let warnings: Vec<&str> = issues
        .iter()
        .filter(|i| i.severity == Severity::Warning)
        .map(|i| i.message.as_str())
        .collect();
    assert!(
        warnings
            .iter()
            .any(|m| m.contains("box1") && m.contains("not draggable")),
        "expected dropped_on warning, got {warnings:?}"
    );
    assert!(
        warnings
            .iter()
            .any(|m| m.contains("box1") && m.contains("not a marker")),
        "expected marker warning, got {warnings:?}"
    );
    assert!(
        warnings
            .iter()
            .any(|m| m.contains("box1") && m.contains("not a media object")),
        "expected media_ends warning, got {warnings:?}"
    );

    let fit_course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m98-m4-fit",
        "title": "M98 M4 Fit",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "drag1",
                        "name": "Drag 1",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 80.0 },
                        "drag": { "targets": ["drop1"] }
                    },
                    {
                        "id": "drop1",
                        "name": "Drop 1",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#16A34A" },
                        "frame": { "x": 300.0, "y": 100.0, "w": 120.0, "h": 80.0 }
                    },
                    {
                        "id": "mk1",
                        "name": "Marker 1",
                        "kind": {
                            "type": "marker",
                            "icon": "info",
                            "color": "#2563EB",
                            "title": "Info",
                            "body": "Body"
                        },
                        "frame": { "x": 500.0, "y": 100.0, "w": 40.0, "h": 40.0 }
                    },
                    {
                        "id": "aud1",
                        "name": "Audio 1",
                        "kind": { "type": "audio", "src": "a.mp3" },
                        "frame": { "x": 600.0, "y": 100.0, "w": 48.0, "h": 48.0 }
                    },
                    {
                        "id": "lot1",
                        "name": "Lottie 1",
                        "kind": { "type": "lottie", "src": "anim.json" },
                        "frame": { "x": 700.0, "y": 100.0, "w": 80.0, "h": 80.0 }
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "dropped_on", "object": "drag1", "target": "drop1" },
                        "action": { "action": "pause_timeline" }
                    },
                    {
                        "when": { "event": "marker_opened", "object": "mk1" },
                        "action": { "action": "pause_timeline" }
                    },
                    {
                        "when": { "event": "marker_closed", "object": "mk1" },
                        "action": { "action": "pause_timeline" }
                    },
                    {
                        "when": { "event": "media_ends", "object": "aud1" },
                        "action": { "action": "pause_timeline" }
                    },
                    {
                        "when": { "event": "media_ends", "object": "lot1" },
                        "action": { "action": "pause_timeline" }
                    }
                ]
            }]
        }]
    }))
    .expect("fit course");

    assert!(fit_course.is_playable());
    let fit_warnings: Vec<String> = fit_course
        .validate()
        .into_iter()
        .filter(|i| i.severity == Severity::Warning)
        .map(|i| i.message)
        .collect();
    assert!(
        !fit_warnings.iter().any(|m| {
            m.contains("not draggable")
                || m.contains("not a marker")
                || m.contains("not a media object")
        }),
        "unexpected fit warnings: {fit_warnings:?}"
    );
}

#[test]
fn m98_m5_validate_trigger_errors_rejects_choice_click_and_feedback_layouts_base_trigger() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m98-m5-validate",
        "title": "M98 M5 Validate",
        "slide_size": { "w": 1280, "h": 720 },
        "feedback_layouts": {
            "id": "feedback_layouts",
            "title": "Feedback layouts",
            "duration_ms": 5000,
            "layers": [{
                "id": "correct",
                "name": "Correct",
                "duration_ms": 5000,
                "objects": [{
                    "id": "ok_btn",
                    "name": "Continue",
                    "kind": { "type": "button", "label": "Continue" },
                    "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 40.0 }
                }]
            }]
        },
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [{
                "id": "q1",
                "title": "Question 1",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "opt1",
                        "name": "Option 1",
                        "kind": { "type": "button", "label": "A" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 48.0 }
                    },
                    {
                        "id": "other_btn",
                        "name": "Other",
                        "kind": { "type": "button", "label": "Other" },
                        "frame": { "x": 100.0, "y": 200.0, "w": 200.0, "h": 48.0 }
                    }
                ],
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

    let q1 = course.slide("q1").expect("q1");
    let click_opt1 = crate::Trigger {
        when: crate::Event::Click {
            object: "opt1".into(),
        },
        action: crate::Action::PauseTimeline { timeline: None },
        condition: None,
        disabled: false,
    };
    let issue = course
        .validate_trigger_errors(q1, None, &click_opt1, false)
        .expect("choice object click must be rejected");
    assert!(issue.message.contains("already picks the answer"));

    let click_other = crate::Trigger {
        when: crate::Event::Click {
            object: "other_btn".into(),
        },
        action: crate::Action::PauseTimeline { timeline: None },
        condition: None,
        disabled: false,
    };
    assert!(
        course
            .validate_trigger_errors(q1, None, &click_other, false)
            .is_none()
    );

    let fb = course.feedback_layouts.as_ref().expect("feedback_layouts");
    let base_trigger = crate::Trigger {
        when: crate::Event::TimelineStarts { layer: None },
        action: crate::Action::PauseTimeline { timeline: None },
        condition: None,
        disabled: false,
    };
    let fb_issue = course
        .validate_trigger_errors(fb, None, &base_trigger, false)
        .expect("feedback_layouts base trigger must be rejected");
    assert!(
        fb_issue
            .message
            .contains("feedback layouts must not have slide triggers")
    );

    let layer_trigger = crate::Trigger {
        when: crate::Event::Click {
            object: "ok_btn".into(),
        },
        action: crate::Action::HideLayer { layer: None },
        condition: None,
        disabled: false,
    };
    assert!(
        course
            .validate_trigger_errors(fb, Some("correct"), &layer_trigger, false)
            .is_none()
    );
}
