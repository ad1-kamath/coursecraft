//! M95 T6: `Layer.hidden_base_objects` model and validation tests.

use crate::{Course, Layer, Severity};

fn course_with_layer(hidden_base_objects: serde_json::Value) -> Course {
    let mut layer = serde_json::json!({
        "id": "l1",
        "name": "Layer 1",
        "duration_ms": 5000,
        "objects": [
            {
                "id": "layer-obj",
                "kind": { "type": "text", "text": "Layer text" },
                "frame": { "x": 100, "y": 100, "w": 200, "h": 40 }
            }
        ]
    });
    if !hidden_base_objects.is_null()
        && let Some(map) = layer.as_object_mut()
    {
        map.insert("hidden_base_objects".into(), hidden_base_objects);
    }

    let raw = serde_json::json!({
        "schema_version": 1,
        "id": "hidden-base-test",
        "title": "Hidden Base Test",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "base-a",
                        "kind": { "type": "text", "text": "Base A" },
                        "frame": { "x": 40, "y": 40, "w": 200, "h": 40 }
                    },
                    {
                        "id": "base-b",
                        "kind": { "type": "text", "text": "Base B" },
                        "frame": { "x": 40, "y": 100, "w": 200, "h": 40 }
                    }
                ],
                "layers": [layer]
            }]
        }]
    })
    .to_string();
    Course::from_json(&raw).expect("valid course json")
}

#[test]
fn m95_t6_hidden_base_objects_default_omitted_and_round_trips() {
    let course = course_with_layer(serde_json::Value::Null);
    let layer = &course.scenes[0].slides[0].layers[0];
    assert!(layer.hidden_base_objects.is_empty());
    assert!(!layer.hides_base_object("base-a"));

    let saved = course.to_json().expect("serialize");
    assert!(!saved.contains("hidden_base_objects"));

    let mut populated = course_with_layer(serde_json::json!(["base-a", "base-b"]));
    let saved_pop = populated.to_json().expect("serialize populated");
    assert!(saved_pop.contains("hidden_base_objects"));

    let reloaded = Course::from_json(&saved_pop).expect("reload");
    let reloaded_layer: &Layer = &reloaded.scenes[0].slides[0].layers[0];
    assert_eq!(reloaded_layer.hidden_base_objects, vec!["base-a", "base-b"]);
    assert!(reloaded_layer.hides_base_object("base-a"));
    assert!(!reloaded_layer.hides_base_object("base-c"));

    // hide_base_objects: true still wins even when hidden_base_objects is empty.
    populated.scenes[0].slides[0].layers[0]
        .hidden_base_objects
        .clear();
    populated.scenes[0].slides[0].layers[0].hide_base_objects = true;
    assert!(populated.scenes[0].slides[0].layers[0].hides_base_object("base-c"));
}

#[test]
fn m95_t6_hidden_base_objects_unknown_and_layer_ids_warn_not_error() {
    let valid = course_with_layer(serde_json::json!(["base-a"]));
    let valid_findings = valid.validate();
    assert!(
        !valid_findings
            .iter()
            .any(|f| f.path.contains("hidden_base_objects")),
        "valid base id should not warn: {valid_findings:?}"
    );
    assert!(valid.is_playable());

    let bad = course_with_layer(serde_json::json!(["base-a", "missing-id", "layer-obj"]));
    assert!(bad.is_playable());
    let findings = bad.validate();
    let hbo_findings: Vec<_> = findings
        .iter()
        .filter(|f| f.path.contains("hidden_base_objects"))
        .collect();
    assert_eq!(
        hbo_findings.len(),
        2,
        "expected 2 warnings: {hbo_findings:?}"
    );
    assert!(hbo_findings.iter().all(|f| f.severity == Severity::Warning));
}
