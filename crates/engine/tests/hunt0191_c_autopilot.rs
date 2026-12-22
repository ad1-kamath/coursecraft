use coursecraft_course::Course;
use coursecraft_engine::autopilot::{AutopilotOptions, prove_course};

fn dd_course(
    drag_items: serde_json::Value,
    drop_targets: serde_json::Value,
    extra: serde_json::Value,
) -> Course {
    let mut q = serde_json::json!({
        "kind": "drag_drop",
        "prompt": "Sort",
        "choices": [],
        "drag_items": drag_items,
        "drop_targets": drop_targets,
        "points": 10,
        "attempts": 1
    });
    if let (Some(obj), Some(ext)) = (q.as_object_mut(), extra.as_object()) {
        for (k, v) in ext {
            obj.insert(k.clone(), v.clone());
        }
    }
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "hunt-dd",
        "title": "Hunt DD",
        "slide_size": { "w": 800, "h": 600 },
        "player": { "show_submit": true },
        "scenes": [{
            "id": "sc1", "title": "Main",
            "slides": [
                {
                    "id": "s1", "title": "Sort", "duration_ms": 5000,
                    "objects": [
                        { "id": "card", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" }, "frame": { "x": 0, "y": 0, "w": 80, "h": 80 } },
                        { "id": "chip", "kind": { "type": "shape", "shape": "rectangle", "fill": "#223344" }, "frame": { "x": 0, "y": 120, "w": 80, "h": 80 } },
                        { "id": "box", "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" }, "frame": { "x": 300, "y": 0, "w": 120, "h": 120 } },
                        { "id": "decoy", "kind": { "type": "shape", "shape": "rectangle", "fill": "#445566" }, "frame": { "x": 500, "y": 0, "w": 120, "h": 120 } }
                    ],
                    "question": q
                },
                { "id": "s2", "title": "Done", "duration_ms": 1000 }
            ]
        }]
    })).expect("parse drag drop course")
}

#[test]
#[ignore = "M108 Part B b3: break-it hunt finding C6"]
fn hunt0191_c_autopilot_fail_stuck_on_return_if_wrong_drag_drop() {
    let c = dd_course(
        serde_json::json!([{ "item": "card", "target": "box" }, { "item": "chip", "target": "decoy" }]),
        serde_json::json!(["box", "decoy"]),
        serde_json::json!({ "return_if_wrong": true }),
    );
    let errors: Vec<_> = c
        .validate()
        .into_iter()
        .filter(|i| i.severity == coursecraft_course::Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    let report = prove_course(&c, AutopilotOptions::default()).expect("prove course");
    assert!(
        report.passed && report.stuck_slides.is_empty(),
        "{} | stuck: {:?}",
        report.plain_summary(),
        report.stuck_slides
    );
}

#[test]
#[ignore = "M108 Part B b3: break-it hunt finding C6"]
fn hunt0191_c_autopilot_fail_stuck_on_two_items_one_shared_target() {
    let c = dd_course(
        serde_json::json!([{ "item": "card", "target": "box" }, { "item": "chip", "target": "box" }]),
        serde_json::json!(["box"]),
        serde_json::json!({ "one_per_target": false }),
    );
    let errors: Vec<_> = c
        .validate()
        .into_iter()
        .filter(|i| i.severity == coursecraft_course::Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    let report = prove_course(&c, AutopilotOptions::default()).expect("prove course");
    assert!(
        report.passed && report.stuck_slides.is_empty(),
        "{} | stuck: {:?}",
        report.plain_summary(),
        report.stuck_slides
    );
}

#[test]
#[ignore = "M108 Part B b3: break-it hunt finding C5"]
fn hunt0191_c_autopilot_stuck_on_freeform_with_bar_submit() {
    let c: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "hunt-freeform",
        "title": "Hunt Freeform",
        "slide_size": { "w": 800, "h": 600 },
        "player": { "show_submit": true },
        "scenes": [{
            "id": "sc1", "title": "Main",
            "slides": [
                {
                    "id": "q", "title": "Pick one", "duration_ms": 4000,
                    "objects": [
                        { "id": "a", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" }, "frame": { "x": 10, "y": 10, "w": 100, "h": 100 }, "states": [{ "name": "selected", "fill": "#334455" }] }
                    ],
                    "triggers": [
                        { "when": { "event": "click", "object": "a" }, "action": { "action": "change_state", "object": "a", "state": "selected" } }
                    ],
                    "question": {
                        "kind": "freeform", "prompt": "Pick one", "choices": [],
                        "attempts": 1, "points": 10,
                        "correct_when": { "object_state": { "object": "a", "state": "selected", "is": true } }
                    }
                },
                { "id": "done", "title": "Done", "duration_ms": 1000 }
            ]
        }]
    })).expect("freeform course");
    let errors: Vec<_> = c
        .validate()
        .into_iter()
        .filter(|i| i.severity == coursecraft_course::Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    let report = prove_course(&c, AutopilotOptions::default()).expect("prove course");
    assert!(
        report.passed && report.stuck_slides.is_empty(),
        "{} | stuck: {:?}",
        report.plain_summary(),
        report.stuck_slides
    );
}
