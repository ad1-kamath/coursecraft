//! Hotspot engine command tests: add, set_hotspot (+ undo), duplicate, paste, group, find (M91 T1).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{HotspotObjectShape, ObjectKind, PathPoint};
use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

#[test]
fn m91_t1_hotspot_commands_undo_duplicate_group_find() {
    let mut s = Session::blank("Hotspot");
    let added = ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "hs1",
            "kind": { "type": "hotspot", "shape": "rect", "label": "Click target" },
            "frame": { "x": 100.0, "y": 100.0, "w": 160.0, "h": 90.0 }
        }),
    );
    assert_eq!(added["id"], "hs1");

    // Switch to freeform without explicit points -> defaults to 4-corner unit rect.
    ok(
        &mut s,
        "object.set_hotspot",
        json!({
            "slide": "slide1",
            "object": "hs1",
            "shape": "freeform",
            "label": "Polygon target"
        }),
    );
    let slide = s.course.slide("slide1").unwrap();
    let (obj, _) = slide.object("hs1").unwrap();
    let ObjectKind::Hotspot {
        shape,
        points,
        label,
    } = &obj.kind
    else {
        panic!("expected Hotspot");
    };
    assert_eq!(*shape, HotspotObjectShape::Freeform);
    assert_eq!(points.len(), 4);
    assert_eq!(label, "Polygon target");

    // Undo restores rect with empty points and old label.
    s.undo().unwrap();
    let (obj_after_undo, _) = s.course.slide("slide1").unwrap().object("hs1").unwrap();
    let ObjectKind::Hotspot {
        shape,
        points,
        label,
    } = &obj_after_undo.kind
    else {
        panic!("expected Hotspot");
    };
    assert_eq!(*shape, HotspotObjectShape::Rect);
    assert!(points.is_empty());
    assert_eq!(label, "Click target");

    // Set explicit freeform points, then switch to oval (clears points).
    ok(
        &mut s,
        "object.set_hotspot",
        json!({
            "slide": "slide1",
            "object": "hs1",
            "shape": "freeform",
            "points": [
                PathPoint { x: 0.0, y: 0.0 },
                PathPoint { x: 1.0, y: 0.5 },
                PathPoint { x: 0.2, y: 1.0 }
            ]
        }),
    );
    ok(
        &mut s,
        "object.set_hotspot",
        json!({
            "slide": "slide1",
            "object": "hs1",
            "shape": "oval"
        }),
    );
    let obj_oval = s
        .course
        .slide("slide1")
        .unwrap()
        .object("hs1")
        .unwrap()
        .0
        .clone();
    assert!(matches!(
        &obj_oval.kind,
        ObjectKind::Hotspot {
            shape: HotspotObjectShape::Oval,
            points,
            ..
        } if points.is_empty()
    ));

    // Duplicate & paste work.
    let dup = ok(
        &mut s,
        "object.duplicate",
        json!({ "slide": "slide1", "object": "hs1" }),
    );
    let hs2 = dup["id"].as_str().unwrap().to_owned();
    assert!(hs2.starts_with("hotspot"));

    let pasted = ok(
        &mut s,
        "object.paste",
        json!({ "slide": "slide1", "objects": [serde_json::to_value(obj_oval).unwrap()] }),
    );
    assert_eq!(pasted["ids"].as_array().unwrap().len(), 1);

    // Group works.
    let grp = ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["hs1", hs2] }),
    );
    assert!(grp["group"].is_string());

    // course.find finds the hotspot's label.
    let found = ok(&mut s, "course.find", json!({ "query": "Click target" }));
    assert!(
        !found["hits"].as_array().unwrap().is_empty(),
        "expected course.find hit for hotspot label: {found}"
    );
}

#[test]
fn m91_t1_hotspot_set_hotspot_rejects_oversized_label() {
    let mut s = Session::blank("Hotspot");
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "hs1",
            "kind": { "type": "hotspot", "shape": "rect", "label": "Keep me" },
            "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 60.0 }
        }),
    );

    let err = s.execute(
        "object.set_hotspot",
        &json!({
            "slide": "slide1",
            "object": "hs1",
            "shape": "freeform",
            "points": [
                { "x": 0.0, "y": 0.0 },
                { "x": 1.0, "y": 0.0 },
                { "x": 0.5, "y": 1.0 }
            ],
            "label": "a".repeat(4097)
        }),
    );
    assert!(err.is_err(), "expected oversized label to be rejected");

    let (obj, _) = s.course.slide("slide1").unwrap().object("hs1").unwrap();
    let ObjectKind::Hotspot {
        shape,
        points,
        label,
    } = &obj.kind
    else {
        panic!("expected Hotspot");
    };
    assert_eq!(*shape, HotspotObjectShape::Rect);
    assert!(points.is_empty());
    assert_eq!(label, "Keep me");
}
