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

fn radio(id: &str, set: Value, initial: &str) -> Value {
    json!({
        "id": id, "frame": { "x": 0, "y": 0, "w": 80, "h": 30 },
        "kind": { "type": "button", "label": id },
        "states": [{ "name": "selected" }], "initial_state": initial, "button_set": set
    })
}

#[test]
fn button_set_round_trips_and_is_omitted_when_unset() {
    let course = course_of(
        json!([radio("a", json!("size"), "normal"), pic("p", json!({}))]),
        json!([]),
    );
    let text = course.to_json().expect("json");
    assert!(text.contains("\"button_set\": \"size\""), "{text}");
    assert_eq!(text.matches("button_set").count(), 1, "omitted when unset");
    let back = Course::from_json(&text).expect("reload");
    assert_eq!(back, course);
}

#[test]
fn two_members_starting_selected_warn_and_long_names_are_refused() {
    let course = course_of(
        json!([
            radio("a", json!("size"), "selected"),
            radio("b", json!("size"), "selected"),
            radio("c", json!("other"), "selected"),
        ]),
        json!([]),
    );
    let w = warnings(&course);
    assert!(w.iter().any(|m| m.contains("both start selected")), "{w:?}");
    assert_eq!(
        w.iter()
            .filter(|m| m.contains("both start selected"))
            .count(),
        1
    );
    let long = "x".repeat(crate::BUTTON_SET_MAX_NAME + 1);
    let bad = course_of(json!([radio("a", json!(long), "normal")]), json!([]));
    assert!(
        bad.validate()
            .iter()
            .any(|i| i.severity == Severity::Error && i.message.contains("selection group"))
    );
}

fn icon_button(label: &str, icon: Value) -> Value {
    json!({
        "id": "ib", "frame": { "x": 0, "y": 0, "w": 160, "h": 50 },
        "kind": { "type": "button", "label": label, "icon": icon }
    })
}

#[test]
fn button_icon_round_trips_and_is_omitted_when_unset() {
    let icon =
        json!({ "name": "home", "path": "M4 4h16v16H4z", "position": "top", "color": "#112233" });
    let course = course_of(json!([icon_button("Home", icon)]), json!([]));
    assert!(
        course
            .validate()
            .iter()
            .all(|i| i.severity != Severity::Error)
    );
    let text = course.to_json().expect("json");
    let back = Course::from_json(&text).expect("reload");
    assert_eq!(back, course);
    let plain = course_of(json!([pic("p", json!({}))]), json!([]));
    assert!(!plain.to_json().expect("json").contains("\"icon\""));
}

#[test]
fn button_icon_is_capped_like_an_icon_object() {
    let long_path = format!("M0 0 {}", "L1 1 ".repeat(crate::ICON_MAX_PATH));
    let bad = [
        json!({ "name": "Not Valid", "path": "M4 4h16v16H4z" }),
        json!({ "name": "home", "path": long_path }),
        json!({ "name": "home", "path": "M4 4 <script>" }),
        json!({ "name": "home", "path": "M4 4h16v16H4z", "color": "blue" }),
    ];
    for icon in bad {
        let course = course_of(json!([icon_button("Go", icon.clone())]), json!([]));
        assert!(
            course
                .validate()
                .iter()
                .any(|i| i.severity == Severity::Error),
            "{icon}"
        );
    }
}

#[test]
fn an_icon_only_button_without_a_label_warns() {
    let icon = json!({ "name": "home", "path": "M4 4h16v16H4z", "position": "only" });
    let course = course_of(json!([icon_button("", icon.clone())]), json!([]));
    assert!(
        warnings(&course)
            .iter()
            .any(|m| m.contains("shows only an icon"))
    );
    let named = course_of(json!([icon_button("Home", icon)]), json!([]));
    assert!(
        warnings(&named)
            .iter()
            .all(|m| !m.contains("shows only an icon"))
    );
}
