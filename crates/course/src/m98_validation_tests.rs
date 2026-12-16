//! M98 validation regression tests (L13, L14, L15).

use crate::{Course, Severity};

#[test]
fn m98_l13_master_draggable_self_target_warns() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m98-l13",
        "title": "M98 L13",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [{
            "id": "m",
            "title": "Master",
            "duration_ms": 5000,
            "objects": [{
                "id": "mb",
                "name": "Master Box",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" },
                "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 80.0 },
                "drag": { "targets": ["mb"] }
            }]
        }],
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "master": "m"
            }]
        }]
    }))
    .expect("course");

    let issues = course.validate();
    assert!(
        issues
            .iter()
            .any(|i| i.severity == Severity::Warning && i.message.contains("lists itself")),
        "expected self-target warning on master draggable object, got {issues:?}"
    );
}

#[test]
fn m98_l14_lookalike_warning_scoped_to_enabled_same_slide_triggers_and_banks() {
    // 1. Cross-slide: s1 and s2 both have object `dup` with state `DRAG_OVER`,
    //    only s2 has an enabled `change_state` trigger -> s1 warns, s2 does not.
    let cross_slide: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m98-l14-cross",
        "title": "M98 L14 Cross",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": [{
                        "id": "dup",
                        "name": "Dup",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 80.0 },
                        "states": [{ "name": "DRAG_OVER", "fill": "#16A34A" }]
                    }]
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "duration_ms": 5000,
                    "objects": [{
                        "id": "dup",
                        "name": "Dup",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 80.0 },
                        "states": [{ "name": "DRAG_OVER", "fill": "#16A34A" }]
                    }],
                    "triggers": [{
                        "when": { "event": "timeline_starts" },
                        "action": { "action": "change_state", "object": "dup", "state": "DRAG_OVER" }
                    }]
                }
            ]
        }]
    }))
    .expect("course");

    let issues = cross_slide.validate();
    let lookalike: Vec<_> = issues
        .iter()
        .filter(|i| i.severity == Severity::Warning && i.message.contains("drag_over"))
        .collect();
    assert_eq!(
        lookalike.len(),
        1,
        "expected only s1 to warn, got {lookalike:?}"
    );
    assert!(
        lookalike[0].path.starts_with("/scenes/0/slides/0/"),
        "expected warning on s1, got {:?}",
        lookalike[0].path
    );

    // 2. Disabled trigger: s1 has only a disabled `change_state` trigger -> s1 still warns.
    let disabled_trigger: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m98-l14-disabled",
        "title": "M98 L14 Disabled",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "dup",
                    "name": "Dup",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" },
                    "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 80.0 },
                    "states": [{ "name": "DRAG_OVER", "fill": "#16A34A" }]
                }],
                "triggers": [{
                    "disabled": true,
                    "when": { "event": "timeline_starts" },
                    "action": { "action": "change_state", "object": "dup", "state": "DRAG_OVER" }
                }]
            }]
        }]
    }))
    .expect("course");

    let issues = disabled_trigger.validate();
    assert!(
        issues
            .iter()
            .any(|i| i.severity == Severity::Warning && i.message.contains("drag_over")),
        "expected look-alike warning when only trigger is disabled, got {issues:?}"
    );

    // 3. Bank slide: a question-bank slide with an enabled `change_state` trigger
    //    setting its object to `Hover` does NOT get a false look-alike warning.
    let bank_slide: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m98-l14-bank",
        "title": "M98 L14 Bank",
        "slide_size": { "w": 1280, "h": 720 },
        "banks": [{
            "id": "bank-1",
            "title": "Bank 1",
            "slides": [{
                "id": "b1",
                "title": "Bank Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "btn",
                    "name": "Btn",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" },
                    "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 80.0 },
                    "states": [{ "name": "Hover", "fill": "#16A34A" }]
                }],
                "triggers": [{
                    "when": { "event": "timeline_starts" },
                    "action": { "action": "change_state", "object": "btn", "state": "Hover" }
                }]
            }]
        }],
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000
            }]
        }]
    }))
    .expect("course");

    let issues = bank_slide.validate();
    assert!(
        !issues
            .iter()
            .any(|i| i.severity == Severity::Warning && i.message.contains("hover")),
        "expected no look-alike warning on bank slide with enabled change_state trigger, got {issues:?}"
    );

    // 4. Master trigger: a slide using master `m` where `m` has an enabled
    //    `change_state` trigger for that object silences the warning on that slide.
    let master_trigger: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m98-l14-master",
        "title": "M98 L14 Master",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [{
            "id": "m",
            "title": "Master",
            "duration_ms": 5000,
            "triggers": [{
                "when": { "event": "timeline_starts" },
                "action": { "action": "change_state", "object": "btn", "state": "Hover" }
            }]
        }],
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "master": "m",
                "objects": [{
                    "id": "btn",
                    "name": "Btn",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" },
                    "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 80.0 },
                    "states": [{ "name": "Hover", "fill": "#16A34A" }]
                }]
            }]
        }]
    }))
    .expect("course");

    let issues = master_trigger.validate();
    assert!(
        !issues
            .iter()
            .any(|i| i.severity == Severity::Warning && i.message.contains("hover")),
        "expected no look-alike warning when master has enabled change_state trigger, got {issues:?}"
    );
}

#[test]
fn m98_l15_invisible_only_state_name_warns_even_with_change_state_trigger() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m98-l15",
        "title": "M98 L15",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "x",
                    "name": "X",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" },
                    "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 80.0 },
                    "states": [{ "name": "\u{200b}", "fill": "#16A34A" }]
                }],
                "triggers": [{
                    "when": { "event": "timeline_starts" },
                    "action": { "action": "change_state", "object": "x", "state": "\u{200b}" }
                }]
            }]
        }]
    }))
    .expect("course");

    let issues = course.validate();
    assert!(
        issues.iter().any(|i| i.severity == Severity::Warning
            && i.path.ends_with("/states/0/name")
            && i.message.contains("invisible characters")),
        "expected invisible characters warning at /states/0/name, got {issues:?}"
    );
}
