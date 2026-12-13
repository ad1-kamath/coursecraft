//! Hotspot object model, validation, strings, and audit tests (M91 T1).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::{Value, json};

use crate::{Course, HotspotObjectShape, ObjectKind, PathPoint, Severity};

const HELLO: &str = include_str!("../../../examples/hello-course/course.json");

fn hotspot_obj(id: &str, kind: Value) -> Value {
    json!({
        "id": id,
        "name": id,
        "kind": kind,
        "frame": { "x": 40.0, "y": 40.0, "w": 120.0, "h": 80.0 }
    })
}

fn course_with_hotspot(kind: Value) -> Course {
    let mut value: Value = serde_json::from_str(HELLO).unwrap();
    let objects = value["scenes"][0]["slides"][0]["objects"]
        .as_array_mut()
        .unwrap();
    objects.push(hotspot_obj("hs1", kind));
    serde_json::from_value(value).unwrap()
}

#[test]
fn m91_t1_hotspot_model_round_trip_and_default_omission() {
    // Default Rect omits shape, points, label.
    let rect_kind: ObjectKind = serde_json::from_value(json!({ "type": "hotspot" })).unwrap();
    let ObjectKind::Hotspot {
        shape,
        points,
        label,
    } = &rect_kind
    else {
        panic!("expected Hotspot");
    };
    assert_eq!(*shape, HotspotObjectShape::Rect);
    assert!(points.is_empty());
    assert!(label.is_empty());
    let rect_json = serde_json::to_value(&rect_kind).unwrap();
    assert_eq!(rect_json, json!({ "type": "hotspot" }));
    assert_eq!(
        serde_json::from_value::<ObjectKind>(rect_json).unwrap(),
        rect_kind
    );

    // Oval round-trip.
    let oval_kind: ObjectKind = serde_json::from_value(json!({
        "type": "hotspot",
        "shape": "oval",
        "label": "Target area"
    }))
    .unwrap();
    let oval_json = serde_json::to_value(&oval_kind).unwrap();
    assert_eq!(oval_json["shape"], "oval");
    assert_eq!(oval_json["label"], "Target area");
    assert!(oval_json.get("points").is_none());
    assert_eq!(
        serde_json::from_value::<ObjectKind>(oval_json).unwrap(),
        oval_kind
    );

    // Freeform round-trip.
    let freeform_kind = ObjectKind::Hotspot {
        shape: HotspotObjectShape::Freeform,
        points: vec![
            PathPoint { x: 0.0, y: 0.0 },
            PathPoint { x: 1.0, y: 0.2 },
            PathPoint { x: 0.5, y: 1.0 },
        ],
        label: "Triangle".into(),
    };
    let freeform_json = serde_json::to_value(&freeform_kind).unwrap();
    assert_eq!(freeform_json["shape"], "freeform");
    assert_eq!(freeform_json["points"].as_array().unwrap().len(), 3);
    assert_eq!(
        serde_json::from_value::<ObjectKind>(freeform_json).unwrap(),
        freeform_kind
    );

    // Unknown field is rejected.
    let err = serde_json::from_value::<ObjectKind>(json!({
        "type": "hotspot",
        "unknown_field": 1
    }))
    .unwrap_err();
    assert!(err.to_string().contains("unknown field"));
}

#[test]
fn m91_t1_hotspot_hostile_values_rejected() {
    // Freeform with < 3 points.
    let too_few = course_with_hotspot(json!({
        "type": "hotspot",
        "shape": "freeform",
        "points": [{ "x": 0.0, "y": 0.0 }, { "x": 1.0, "y": 1.0 }]
    }));
    assert!(
        too_few
            .validate()
            .iter()
            .any(|i| i.severity == Severity::Error && i.path.contains("kind/points"))
    );

    // Freeform with > 2000 points.
    let too_many_pts: Vec<Value> = (0..=crate::PATH_MAX_POINTS)
        .map(|i| {
            let t = (i % 100) as f32 / 100.0;
            json!({ "x": t, "y": t })
        })
        .collect();
    let too_many = course_with_hotspot(json!({
        "type": "hotspot",
        "shape": "freeform",
        "points": too_many_pts
    }));
    assert!(
        too_many
            .validate()
            .iter()
            .any(|i| i.severity == Severity::Error && i.path.contains("kind/points"))
    );

    // Freeform with out-of-range coordinate (> 1.0).
    let out_of_range = course_with_hotspot(json!({
        "type": "hotspot",
        "shape": "freeform",
        "points": [
            { "x": 0.0, "y": 0.0 },
            { "x": 1.5, "y": 0.0 },
            { "x": 0.5, "y": 1.0 }
        ]
    }));
    assert!(
        out_of_range
            .validate()
            .iter()
            .any(|i| i.severity == Severity::Error && i.path.contains("kind/points"))
    );

    // Freeform with NaN coordinate (in-memory).
    let mut nan_course = course_with_hotspot(json!({
        "type": "hotspot",
        "shape": "freeform",
        "points": [
            { "x": 0.0, "y": 0.0 },
            { "x": 1.0, "y": 0.0 },
            { "x": 0.5, "y": 1.0 }
        ]
    }));
    if let ObjectKind::Hotspot { points, .. } = &mut nan_course.scenes[0].slides[0]
        .objects
        .last_mut()
        .unwrap()
        .kind
    {
        points[1].x = f32::NAN;
    }
    assert!(
        nan_course
            .validate()
            .iter()
            .any(|i| i.severity == Severity::Error && i.path.contains("kind/points"))
    );

    // Rect or Oval with non-empty points.
    for shape in ["rect", "oval"] {
        let non_empty = course_with_hotspot(json!({
            "type": "hotspot",
            "shape": shape,
            "points": [{ "x": 0.0, "y": 0.0 }]
        }));
        assert!(
            non_empty
                .validate()
                .iter()
                .any(|i| i.severity == Severity::Error && i.path.contains("kind/points")),
            "shape {shape} should reject non-empty points"
        );
    }
}

#[test]
fn m91_t1_hotspot_strings_and_audit() {
    let mut course = course_with_hotspot(json!({
        "type": "hotspot",
        "label": "Open map detail"
    }));
    let (hits, truncated) = crate::strings::find_in_course(&course, "map detail", false, false);
    assert!(!truncated);
    let hit = hits
        .iter()
        .find(|h| h.object.as_deref() == Some("hs1") && h.field == "label")
        .expect("expected hotspot label in find_in_course hits");
    let location = crate::strings::Location {
        slide: hit.slide.clone(),
        object: hit.object.clone(),
        layer: hit.layer.clone(),
        field: hit.field.clone(),
    };
    let target = crate::strings::string_mut(&mut course, &location)
        .expect("expected mutable target for hotspot label");
    let outcome =
        crate::strings::replace_in_target(target, "map detail", "floor plan", false, false, 4096);
    assert_eq!(outcome.replaced, 1);
    let ObjectKind::Hotspot { label, .. } =
        &course.scenes[0].slides[0].objects.last().unwrap().kind
    else {
        panic!("expected Hotspot");
    };
    assert_eq!(label, "Open floor plan");

    // Labeled hotspot has no control-name finding.
    let labeled_findings = course.audit().findings;
    assert!(
        !labeled_findings
            .iter()
            .any(|f| f.object.as_deref() == Some("hs1") && f.check == "control-name"),
        "labeled hotspot should pass control-name: {labeled_findings:?}"
    );

    // Unlabeled interactive hotspot triggers control-name error.
    if let ObjectKind::Hotspot { label, .. } =
        &mut course.scenes[0].slides[0].objects.last_mut().unwrap().kind
    {
        label.clear();
    }
    let unlabeled_findings = course.audit().findings;
    assert!(
        unlabeled_findings
            .iter()
            .any(|f| f.object.as_deref() == Some("hs1") && f.check == "control-name"),
        "unlabeled hotspot should fail control-name: {unlabeled_findings:?}"
    );
}
