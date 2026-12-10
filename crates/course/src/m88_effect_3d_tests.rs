//! The 3-D effect on pictures, shapes and buttons: save and load, clamps, validation (M88 T5).

use crate::{BevelProfile, Course, Effect3d, ObjectKind};
use serde_json::{Value, json};

fn course_json(kind: &Value) -> String {
    json!({
        "schema_version": 1, "id": "c-m88", "title": "M88",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "s1", "title": "Scene", "slides": [{
            "id": "slide1", "title": "Slide", "background": "#FFFFFF", "duration_ms": 3000,
            "objects": [{ "id": "o", "kind": kind, "frame": { "x": 0, "y": 0, "w": 100, "h": 50 } }]
        }] }]
    })
    .to_string()
}

fn kinds() -> [Value; 3] {
    [
        json!({ "type": "shape", "shape": "ellipse", "fill": "#336699" }),
        json!({ "type": "button", "label": "Go" }),
        json!({ "type": "image", "src": "media/a.png", "alt": "a" }),
    ]
}

fn effect_of(course: &Course) -> Option<Effect3d> {
    match &course.slide("slide1")?.object("o")?.0.kind {
        ObjectKind::Shape { effect_3d, .. }
        | ObjectKind::Button { effect_3d, .. }
        | ObjectKind::Image { effect_3d, .. } => effect_3d.clone(),
        _ => None,
    }
}

#[test]
fn round_trip_and_omitted_when_unset() {
    for mut kind in kinds() {
        let plain = Course::from_json(&course_json(&kind)).expect("loads");
        assert!(!plain.to_json().expect("json").contains("effect_3d"));
        kind["effect_3d"] = json!({
            "rot_x": 20, "rot_y": -30, "perspective": 40, "depth": 12,
            "depth_color": "#112233",
            "bevel": { "profile": "step", "width": 6, "height": 4 }
        });
        let course = Course::from_json(&course_json(&kind)).expect("loads");
        let e = effect_of(&course).expect("effect");
        assert_eq!(e.rot_y, -30.0);
        assert_eq!(e.bevel.expect("bevel").profile, BevelProfile::Step);
        let again = Course::from_json(&course.to_json().expect("json")).expect("reloads");
        assert_eq!(effect_of(&again), Some(e));
    }
}

#[test]
fn hostile_numbers_clamp_on_load() {
    for mut kind in kinds() {
        kind["effect_3d"] = json!({
            "rot_x": 1.0e30, "rot_y": -1.0e30, "perspective": 1.0e30, "depth": -5.0e9,
            "bevel": { "width": 1.0e30, "height": 1.0e30 }
        });
        let course = Course::from_json(&course_json(&kind)).expect("loads");
        let e = effect_of(&course).expect("effect");
        assert_eq!((e.rot_x, e.rot_y), (80.0, -80.0));
        assert_eq!((e.perspective, e.depth), (100.0, 0.0));
        let bevel = e.bevel.expect("bevel");
        assert_eq!((bevel.width, bevel.height), (60.0, 60.0));
        assert!(course.first_error().is_none());
    }
}

#[test]
fn an_all_flat_effect_is_inert_and_a_bad_colour_is_an_error() {
    assert!(Effect3d::default().is_inert());
    let deep = Effect3d {
        depth: 20.0,
        ..Effect3d::default()
    };
    assert!(!deep.is_inert());
    let mut kind = kinds()[0].clone();
    kind["effect_3d"] = json!({ "rot_x": 10, "depth_color": "red" });
    let course = Course::from_json(&course_json(&kind)).expect("loads");
    assert!(course.first_error().is_some(), "bad colour refused");
}

#[test]
fn unknown_fields_are_refused() {
    let mut kind = kinds()[0].clone();
    kind["effect_3d"] = json!({ "rot_x": 10, "spin": 4 });
    assert!(Course::from_json(&course_json(&kind)).is_err());
}

#[test]
fn an_inert_effect_loads_as_none_and_a_non_finite_bevel_is_no_bevel() {
    use crate::Bevel;
    for kind in kinds() {
        for effect in [
            json!({}),
            json!({ "bevel": { "width": 0, "height": 0 } }),
            json!({ "bevel": { "width": 1e100, "height": 1e100 } }),
        ] {
            let mut kind = kind.clone();
            kind["effect_3d"] = effect.clone();
            let course = Course::from_json(&course_json(&kind)).expect("loads");
            assert_eq!(effect_of(&course), None, "{effect}");
            assert!(!course.to_json().expect("json").contains("effect_3d"));
        }
    }
    let bevel = Bevel {
        width: f32::NAN,
        height: f32::INFINITY,
        ..Bevel::default()
    }
    .sanitised();
    assert!(bevel.is_flat() && bevel.width == 0.0 && bevel.height == 0.0);
    // An omitted size still takes the default.
    let mut kind = kinds()[0].clone();
    kind["effect_3d"] = json!({ "bevel": {} });
    let course = Course::from_json(&course_json(&kind)).expect("loads");
    assert_eq!(
        effect_of(&course).and_then(|e| e.bevel).map(|b| b.width),
        Some(8.0)
    );
}
