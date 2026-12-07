//! Spotlight objects: JSON shape, defaults, target and effect validation
//! (course-model.md › Spotlight).

use serde_json::{Value, json};

use crate::{Course, Issue, ObjectKind, Severity, SpotlightHole};

const HELLO: &str = include_str!("../../../examples/hello-course/course.json");

fn object(id: &str, kind: Value) -> Value {
    json!({
        "id": id,
        "name": id,
        "kind": kind,
        "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 60.0 }
    })
}

fn rect(id: &str) -> Value {
    object(
        id,
        json!({ "type": "shape", "shape": "rectangle", "fill": "#336699" }),
    )
}

/// Hello course with `base` objects added to its first slide.
fn course_with(base: Vec<Value>, edit: impl FnOnce(&mut Value)) -> Course {
    let mut value: Value = serde_json::from_str(HELLO).unwrap();
    {
        let slide = &mut value["scenes"][0]["slides"][0];
        let objects = slide["objects"].as_array_mut().unwrap();
        objects.extend(base);
        edit(slide);
    }
    serde_json::from_value(value).unwrap()
}

fn issues_at(course: &Course, needle: &str) -> Vec<Issue> {
    course
        .validate()
        .into_iter()
        .filter(|i| i.path.contains(needle))
        .collect()
}

fn spot(targets: &[&str]) -> Value {
    object("spot", json!({ "type": "spotlight", "targets": targets }))
}

#[test]
fn spotlight_round_trips_with_defaults_omitted() {
    let kind: ObjectKind =
        serde_json::from_value(json!({ "type": "spotlight", "targets": ["a"] })).unwrap();
    let ObjectKind::Spotlight {
        opacity,
        padding,
        hole,
        ..
    } = &kind
    else {
        panic!("not a spotlight");
    };
    assert!((*opacity - 0.6).abs() < 1e-6);
    assert!((*padding - 8.0).abs() < 1e-6);
    assert_eq!(*hole, SpotlightHole::Match);
    let out = serde_json::to_value(&kind).unwrap();
    for key in ["opacity", "padding", "hole", "veil", "shape", "adjust"] {
        assert!(out.get(key).is_none(), "{key} should be omitted: {out}");
    }
    assert_eq!(out["targets"], json!(["a"]));
    assert_eq!(serde_json::from_value::<ObjectKind>(out).unwrap(), kind);
}

#[test]
fn non_default_fields_are_written() {
    let kind: ObjectKind = serde_json::from_value(json!({
        "type": "spotlight", "hole": "rounded", "shape": "ellipse", "adjust": [0.2],
        "veil": "#112233", "opacity": 0.4, "padding": 12.0
    }))
    .unwrap();
    let out = serde_json::to_value(&kind).unwrap();
    assert_eq!(out["hole"], "rounded");
    assert_eq!(out["veil"], "#112233");
    assert!(out.get("opacity").is_some() && out.get("padding").is_some());
    assert!(out.get("targets").is_none());
}

#[test]
fn standalone_spotlight_without_shape_is_error() {
    let course = course_with(vec![object("spot", json!({ "type": "spotlight" }))], |_| {});
    let found = issues_at(&course, "objects");
    let errors: Vec<_> = found
        .iter()
        .filter(|i| i.severity == Severity::Error)
        .collect();
    assert_eq!(errors.len(), 1, "{found:?}");
    assert!(errors[0].path.ends_with("kind/shape"), "{}", errors[0].path);
}

#[test]
fn standalone_spotlight_with_shape_is_valid() {
    let course = course_with(
        vec![object(
            "spot",
            json!({ "type": "spotlight", "shape": "ellipse" }),
        )],
        |_| {},
    );
    assert!(issues_at(&course, "kind/").is_empty());
}

#[test]
fn spotlight_target_that_is_spotlight_is_error() {
    let other = object("other", json!({ "type": "spotlight", "shape": "ellipse" }));
    let course = course_with(vec![other, spot(&["other"])], |_| {});
    let found = issues_at(&course, "kind/targets");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].severity, Severity::Error);
    assert!(found[0].path.ends_with("kind/targets/0"));
}

#[test]
fn spotlight_unknown_target_warns() {
    let course = course_with(vec![spot(&["missing"])], |_| {});
    let found = issues_at(&course, "kind/targets");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].severity, Severity::Warning);
    assert!(found[0].path.ends_with("kind/targets/0"));
}

#[test]
fn spotlight_target_on_other_layer_warns() {
    let course = course_with(vec![rect("far")], |slide| {
        slide["layers"] = json!([{
            "id": "lay", "name": "Layer",
            "objects": [spot(&["far"])]
        }]);
    });
    let found = issues_at(&course, "kind/targets");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].severity, Severity::Warning);
    assert!(found[0].path.ends_with("kind/targets/0"));
}

#[test]
fn spotlight_target_in_scroll_panel_warns() {
    let panel = object(
        "panel",
        json!({ "type": "scroll_panel", "content_height": 600.0 }),
    );
    let mut inside = rect("inside");
    inside["panel"] = json!("panel");
    let course = course_with(vec![panel, inside, spot(&["inside"])], |_| {});
    let found = issues_at(&course, "kind/targets");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].severity, Severity::Warning);
    assert!(found[0].path.ends_with("kind/targets/0"));
}

#[test]
fn spotlight_group_target_is_valid() {
    let mut a = rect("a");
    a["group"] = json!("g1");
    let mut b = rect("b");
    b["group"] = json!("g1");
    let course = course_with(vec![a, b, spot(&["g1"])], |slide| {
        slide["groups"] = json!([{ "id": "g1", "name": "Group" }]);
    });
    assert!(issues_at(&course, "kind/targets").is_empty());
    assert!(
        course
            .validate()
            .iter()
            .all(|i| i.severity != Severity::Error),
        "{:?}",
        course.validate()
    );
}

#[test]
fn spotlight_out_of_range_numbers_warn() {
    let course = course_with(
        vec![object(
            "spot",
            json!({ "type": "spotlight", "shape": "ellipse", "opacity": 1.5, "padding": 500.0 }),
        )],
        |_| {},
    );
    let found = issues_at(&course, "kind/");
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.iter().all(|i| i.severity == Severity::Warning));
}

#[test]
fn spotlight_entrance_uses_spotlight_registry() {
    let with_entrance = |entrance: Value| {
        let mut o = object("spot", json!({ "type": "spotlight", "shape": "ellipse" }));
        o["entrance"] = entrance;
        course_with(vec![o], |_| {})
    };
    let errors = |course: &Course| {
        issues_at(course, "entrance")
            .into_iter()
            .filter(|i| i.severity == Severity::Error)
            .count()
    };
    assert_eq!(
        errors(&with_entrance(json!({ "effect": { "type": "wipe" } }))),
        1
    );
    assert_eq!(
        errors(&with_entrance(json!({ "effect": { "type": "grow" } }))),
        0
    );
    assert_eq!(
        errors(&with_entrance(
            json!({ "effect": { "type": "fade" }, "sequence": "by_letter" })
        )),
        1
    );
}

#[test]
fn spotlight_registry_lists_four_effects() {
    let ids: Vec<_> = crate::SPOTLIGHT_EFFECTS.iter().map(|d| d.id).collect();
    assert_eq!(ids, ["appear", "fade", "grow", "shrink"]);
    assert_eq!(
        crate::spotlight_effect_def("grow").unwrap().exit_label,
        "Open"
    );
    assert!(crate::spotlight_effect_def("wipe").is_none());
}

fn spot_with_anim(which: &str, effect: &str) -> Course {
    let mut o = object("spot", json!({ "type": "spotlight", "shape": "ellipse" }));
    o[which] = json!({ "effect": { "type": effect } });
    course_with(vec![o], |_| {})
}

#[test]
fn spotlight_effects_give_no_diagnostics() {
    for which in ["entrance", "exit"] {
        for effect in ["appear", "fade", "grow", "shrink"] {
            let course = spot_with_anim(which, effect);
            let found = issues_at(&course, which);
            assert!(found.is_empty(), "{which} {effect}: {found:?}");
        }
    }
}

#[test]
fn spotlight_unknown_effect_gives_one_diagnostic() {
    let course = spot_with_anim("entrance", "nope");
    let found = issues_at(&course, "entrance");
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn spotlight_on_master_is_error() {
    let mut value: Value = serde_json::from_str(HELLO).unwrap();
    value["masters"] = json!([{
        "id": "m1", "title": "Look",
        "objects": [object("spot", json!({ "type": "spotlight", "shape": "ellipse" }))]
    }]);
    let course: Course = serde_json::from_value(value).unwrap();
    let found: Vec<Issue> = course
        .validate()
        .into_iter()
        .filter(|i| i.path.starts_with("/masters/0/objects/0") && i.severity == Severity::Error)
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].message.contains("spotlight"), "{found:?}");
    assert!(course.first_error().is_some());
}

#[test]
fn spotlight_effect_options_are_error() {
    let mut o = object("spot", json!({ "type": "spotlight", "shape": "ellipse" }));
    o["entrance"] = json!({ "effect": { "type": "fade", "from": "left" } });
    let course = course_with(vec![o], |_| {});
    let errors: Vec<Issue> = issues_at(&course, "entrance")
        .into_iter()
        .filter(|i| i.severity == Severity::Error)
        .collect();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].message.contains("option"), "{errors:?}");
}

#[test]
fn spotlight_target_error_found_when_warnings_are_skipped() {
    let other = object("other", json!({ "type": "spotlight", "shape": "ellipse" }));
    let mut second = spot(&["other"]);
    second["id"] = json!("spot2");
    let course = course_with(vec![spot(&["missing"]), other, second], |_| {});
    let first = course.first_error().expect("the spotlight-target error");
    assert!(first.path.ends_with("kind/targets/0"), "{first:?}");
    assert!(first.message.contains("another spotlight"), "{first:?}");
}

#[test]
fn spotlight_group_target_with_scroll_panel_member_warns() {
    let panel = object(
        "panel",
        json!({ "type": "scroll_panel", "content_height": 600.0 }),
    );
    let mut a = rect("a");
    a["group"] = json!("g1");
    a["panel"] = json!("panel");
    let mut b = rect("b");
    b["group"] = json!("g1");
    let course = course_with(vec![panel, a, b, spot(&["g1"])], |slide| {
        slide["groups"] = json!([{ "id": "g1", "name": "Group" }]);
    });
    let found = issues_at(&course, "kind/targets");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].severity, Severity::Warning);
    assert!(found[0].message.contains("scrolling panel"), "{found:?}");
}
