//! M94 T3: DoubleClick & ClickOutside model, validation, logic_guard, and audit tests.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::json;

use crate::{AuditSeverity, Course, Event, Severity};

fn course_with(masters: serde_json::Value, slide: serde_json::Value) -> Course {
    let raw = json!({
        "schema_version": crate::SCHEMA_VERSION,
        "id": "m94-t3-test",
        "title": "M94 T3",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": masters,
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [slide]
        }]
    });
    serde_json::from_value(raw).unwrap()
}

#[test]
fn m94_t3_double_click_and_click_outside_serde_round_trip() {
    let dc = Event::DoubleClick {
        object: "btn-1".into(),
    };
    let co = Event::ClickOutside {
        object: "dlg-panel".into(),
    };
    assert_eq!(dc.subject_object(), Some("btn-1"));
    assert_eq!(co.subject_object(), Some("dlg-panel"));

    let dc_json = serde_json::to_value(&dc).unwrap();
    assert_eq!(
        dc_json,
        json!({ "event": "double_click", "object": "btn-1" })
    );
    assert_eq!(serde_json::from_value::<Event>(dc_json).unwrap(), dc);

    let co_json = serde_json::to_value(&co).unwrap();
    assert_eq!(
        co_json,
        json!({ "event": "click_outside", "object": "dlg-panel" })
    );
    assert_eq!(serde_json::from_value::<Event>(co_json).unwrap(), co);
}

#[test]
fn m94_t3_validation_accepts_object_and_interactive_group_rejects_missing() {
    let mut course = course_with(
        json!([]),
        json!({
            "id": "s1",
            "title": "Slide",
            "duration_ms": 5000,
            "objects": [
                {
                    "id": "btn1",
                    "kind": { "type": "button", "label": "Go" },
                    "frame": { "x": 10, "y": 10, "w": 100, "h": 40 }
                },
                {
                    "id": "g_child",
                    "group": "grp1",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#225588" },
                    "frame": { "x": 150, "y": 10, "w": 100, "h": 40 }
                }
            ],
            "groups": [{
                "id": "grp1",
                "name": "Interactive Group",
                "interactive": true
            }],
            "triggers": [
                {
                    "when": { "event": "double_click", "object": "btn1" },
                    "action": { "action": "complete_course", "status": "completed" }
                },
                {
                    "when": { "event": "click_outside", "object": "grp1" },
                    "action": { "action": "complete_course", "status": "completed" }
                }
            ]
        }),
    );

    assert!(
        course.first_error().is_none(),
        "expected no validation errors, got: {:?}",
        course.validate()
    );

    // Missing object should fail validation for both DoubleClick and ClickOutside.
    course.scenes[0].slides[0].triggers[0].when = Event::DoubleClick {
        object: "missing_dc".into(),
    };
    course.scenes[0].slides[0].triggers[1].when = Event::ClickOutside {
        object: "missing_co".into(),
    };
    let errors: Vec<_> = course
        .validate()
        .into_iter()
        .filter(|i| i.severity == Severity::Error)
        .collect();
    assert!(
        errors.iter().any(|e| e.message.contains("missing_dc")),
        "expected error naming missing_dc, got {errors:?}"
    );
    assert!(
        errors.iter().any(|e| e.message.contains("missing_co")),
        "expected error naming missing_co, got {errors:?}"
    );
}

#[test]
fn m94_t3_masters_play_resolves_and_renames_both_events() {
    let course = course_with(
        json!([{
            "id": "m1",
            "title": "Master",
            "duration_ms": 5000,
            "objects": [{
                "id": "m_btn",
                "kind": { "type": "button", "label": "Master Btn" },
                "frame": { "x": 10, "y": 10, "w": 100, "h": 40 }
            }],
            "triggers": [
                {
                    "when": { "event": "double_click", "object": "m_btn" },
                    "action": { "action": "complete_course", "status": "completed" }
                },
                {
                    "when": { "event": "click_outside", "object": "m_btn" },
                    "action": { "action": "complete_course", "status": "completed" }
                }
            ]
        }]),
        json!({
            "id": "s1",
            "title": "Slide",
            "duration_ms": 5000,
            "master": "m1",
            "objects": [{
                "id": "m_btn",
                "kind": { "type": "button", "label": "Slide Btn" },
                "frame": { "x": 200, "y": 10, "w": 100, "h": 40 }
            }]
        }),
    );

    let play = course.for_play();
    let resolved = play.slide("s1").unwrap();
    let master_obj_id = resolved
        .objects
        .iter()
        .find(|o| o.id != "m_btn")
        .map(|o| o.id.as_str())
        .unwrap_or("m_btn");
    assert_ne!(master_obj_id, "m_btn", "master object should be prefixed");
    assert!(
        resolved.triggers.iter().any(|t| {
            matches!(&t.when, Event::DoubleClick { object } if object == master_obj_id)
        })
    );
    assert!(
        resolved.triggers.iter().any(|t| {
            matches!(&t.when, Event::ClickOutside { object } if object == master_obj_id)
        })
    );
}

#[test]
fn m94_t3_logic_guard_warns_double_click_only_and_clears_with_click_or_key() {
    let mut course = course_with(
        json!([]),
        json!({
            "id": "s1",
            "title": "Slide",
            "duration_ms": 5000,
            "objects": [{
                "id": "btn1",
                "kind": { "type": "button", "label": "Go" },
                "frame": { "x": 10, "y": 10, "w": 100, "h": 40 }
            }],
            "triggers": [{
                "when": { "event": "double_click", "object": "btn1" },
                "action": { "action": "complete_course", "status": "completed" }
            }]
        }),
    );

    let warnings: Vec<_> = course
        .validate()
        .into_iter()
        .filter(|i| i.severity == Severity::Warning && i.message.contains("Double-click"))
        .collect();
    assert_eq!(warnings.len(), 1);
    assert_eq!(
        warnings[0].message,
        "Double-click has no keyboard equivalent; add a click or key trigger too."
    );
    assert_eq!(warnings[0].path, "/scenes/0/slides/0/triggers/0");

    // Adding a Click trigger on the same object clears the warning.
    course.scenes[0].slides[0].triggers.push(
        serde_json::from_value(json!({
            "when": { "event": "click", "object": "btn1" },
            "action": { "action": "complete_course", "status": "completed" }
        }))
        .unwrap(),
    );
    assert!(
        course
            .validate()
            .into_iter()
            .all(|i| !i.message.contains("Double-click"))
    );

    // Replacing Click with KeyPressed { object: None } matching the action also clears it.
    course.scenes[0].slides[0].triggers[1] = serde_json::from_value(json!({
        "when": { "event": "key_pressed", "key": "Enter" },
        "action": { "action": "complete_course", "status": "completed" }
    }))
    .unwrap();
    assert!(
        course
            .validate()
            .into_iter()
            .all(|i| !i.message.contains("Double-click"))
    );
}

#[test]
fn m94_t3_logic_guard_allows_dialog_layer_click_outside_escape() {
    let modal_trap_warnings = |course: &Course| -> Vec<_> {
        course
            .validate()
            .into_iter()
            .filter(|i| {
                i.severity == Severity::Warning
                    && i.message
                        .contains("blocks clicks on the slide and has no way to close or leave")
            })
            .collect()
    };

    let mut course = course_with(
        json!([]),
        json!({
            "id": "s1",
            "title": "Slide",
            "duration_ms": 5000,
            "objects": [{
                "id": "open_btn",
                "kind": { "type": "button", "label": "Open" },
                "frame": { "x": 10, "y": 10, "w": 100, "h": 40 }
            }],
            "triggers": [
                {
                    "when": { "event": "click", "object": "open_btn" },
                    "action": { "action": "show_layer", "layer": "dlg" }
                }
            ],
            "layers": [{
                "id": "dlg",
                "name": "Modal Overlay",
                "duration_ms": 5000,
                "prevent_base_clicks": true,
                "objects": [{
                    "id": "dlg_title",
                    "kind": { "type": "text", "text": "Hello" },
                    "frame": { "x": 100, "y": 100, "w": 200, "h": 40 }
                }],
                "triggers": []
            }]
        }),
    );

    // Without any escape trigger, the modal overlay must be flagged as a trap.
    let warnings = modal_trap_warnings(&course);
    assert_eq!(
        warnings.len(),
        1,
        "modal layer without escape trigger should warn: {warnings:?}"
    );

    // A slide-level ClickOutside targeting a base-layer object is blocked while modal,
    // so the modal-trap warning must still fire.
    course.scenes[0].slides[0].triggers.push(
        serde_json::from_value(json!({
            "when": { "event": "click_outside", "object": "open_btn" },
            "action": { "action": "hide_layer", "layer": "dlg" }
        }))
        .unwrap(),
    );
    let warnings = modal_trap_warnings(&course);
    assert_eq!(
        warnings.len(),
        1,
        "ClickOutside on a base-layer object should not escape a modal layer: {warnings:?}"
    );

    // A slide-level ClickOutside targeting an object on the modal layer escapes the trap.
    course.scenes[0].slides[0].triggers[1] = serde_json::from_value(json!({
        "when": { "event": "click_outside", "object": "dlg_title" },
        "action": { "action": "hide_layer", "layer": "dlg" }
    }))
    .unwrap();
    let warnings = modal_trap_warnings(&course);
    assert!(
        warnings.is_empty(),
        "modal layer with slide-level ClickOutside hide_layer on layer object should not warn: {warnings:?}"
    );

    // A slide-level DoubleClick targeting an object on the modal layer also escapes the trap.
    course.scenes[0].slides[0].triggers[1] = serde_json::from_value(json!({
        "when": { "event": "double_click", "object": "dlg_title" },
        "action": { "action": "hide_layer", "layer": "dlg" }
    }))
    .unwrap();
    let warnings = modal_trap_warnings(&course);
    assert!(
        warnings.is_empty(),
        "modal layer with slide-level DoubleClick hide_layer on layer object should not warn: {warnings:?}"
    );
}

#[test]
fn m94_t3_audit_warns_double_click_without_keyboard_equivalent() {
    let course = course_with(
        json!([]),
        json!({
            "id": "s1",
            "title": "Slide",
            "duration_ms": 5000,
            "objects": [{
                "id": "card1",
                "name": "Card",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#225588" },
                "frame": { "x": 10, "y": 10, "w": 100, "h": 40 }
            }],
            "triggers": [{
                "when": { "event": "double_click", "object": "card1" },
                "action": { "action": "complete_course", "status": "completed" }
            }]
        }),
    );

    let report = course.audit();
    let dc_findings: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.check == "double-click-keyboard")
        .collect();
    assert_eq!(dc_findings.len(), 1);
    assert_eq!(dc_findings[0].severity, AuditSeverity::Warning);
    assert_eq!(dc_findings[0].criterion, "2.1.1 Keyboard");
    assert_eq!(dc_findings[0].slide.as_deref(), Some("s1"));
    assert_eq!(dc_findings[0].object.as_deref(), Some("card1"));
    assert_eq!(
        dc_findings[0].message,
        "Double-click has no keyboard equivalent; add a click or key trigger too."
    );
}
