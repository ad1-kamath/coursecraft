//! M83 step C model rules: zoomable pictures, button icons and button sets.

use crate::{Course, ObjectKind, Severity};
use serde_json::{Value, json};

fn course_of(objects: Value, groups: Value) -> Course {
    let text = json!({
        "schema_version": 1, "id": "c83c", "title": "C",
        "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
            "id": "s1", "title": "One", "objects": objects, "groups": groups }] }]
    })
    .to_string();
    Course::from_json(&text).expect("loads")
}

fn warnings(course: &Course) -> Vec<String> {
    course
        .validate()
        .into_iter()
        .filter(|i| i.severity == Severity::Warning)
        .map(|i| i.message)
        .collect()
}

fn pic(id: &str, extra: Value) -> Value {
    let mut object = json!({
        "id": id, "frame": { "x": 0, "y": 0, "w": 100, "h": 50 },
        "kind": { "type": "image", "src": "media/p.png", "alt": "Pic", "zoomable": true }
    });
    if let (Some(map), Some(extra)) = (object.as_object_mut(), extra.as_object()) {
        for (k, v) in extra {
            map.insert(k.clone(), v.clone());
        }
    }
    object
}

#[test]
fn zoomable_round_trips_and_is_omitted_when_false() {
    let on = course_of(json!([pic("a", json!({}))]), json!([]));
    let saved = on.to_json().expect("saves");
    assert!(saved.contains("\"zoomable\": true"));
    assert_eq!(Course::from_json(&saved).expect("reloads"), on);
    let slide = on.slide("s1").expect("slide");
    assert!(matches!(
        slide.object("a").expect("a").0.kind,
        ObjectKind::Image { zoomable: true, .. }
    ));
    let mut off = on.clone();
    if let Some(slide) = off.slide_mut("s1")
        && let Some(object) = slide.objects.first_mut()
        && let ObjectKind::Image { zoomable, .. } = &mut object.kind
    {
        *zoomable = false;
    }
    assert!(!off.to_json().expect("saves").contains("zoomable"));
}

#[test]
fn a_zoomable_picture_that_cannot_zoom_is_warned_about() {
    let fine = course_of(json!([pic("a", json!({}))]), json!([]));
    assert!(
        warnings(&fine).iter().all(|w| !w.contains("zoomable")),
        "{:?}",
        warnings(&fine)
    );

    let decorative = course_of(json!([pic("a", json!({ "decorative": true }))]), json!([]));
    assert!(
        warnings(&decorative)
            .iter()
            .any(|w| w.contains("zoomable") && w.contains("decorative")),
        "{:?}",
        warnings(&decorative)
    );

    let grouped = course_of(
        json!([pic("a", json!({ "group": "g" })), {
            "id": "t", "group": "g", "frame": { "x": 0, "y": 60, "w": 50, "h": 20 },
            "kind": { "type": "text", "text": "x" } }]),
        json!([{ "id": "g", "interactive": true }]),
    );
    assert!(
        warnings(&grouped)
            .iter()
            .any(|w| w.contains("zoomable") && w.contains("interactive group")),
        "{:?}",
        warnings(&grouped)
    );
}
