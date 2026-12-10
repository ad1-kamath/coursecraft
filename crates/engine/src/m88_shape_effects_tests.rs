//! Reflection and soft edge on shapes and buttons through `object.set_effects` (M88 T4).

use coursecraft_course::{ObjectKind, Reflection};
use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn session() -> Session {
    let mut s = Session::blank("Effects");
    for (id, kind) in [
        (
            "box",
            json!({ "type": "shape", "shape": "rounded_rectangle", "fill": "#336699" }),
        ),
        ("btn", json!({ "type": "button", "label": "Go" })),
        ("txt", json!({ "type": "text", "text": "Plain" })),
        (
            "pic",
            json!({ "type": "image", "src": "media/pic.png", "alt": "A picture" }),
        ),
    ] {
        ok(
            &mut s,
            "object.add",
            json!({
                "slide": "slide1", "id": id, "kind": kind,
                "frame": { "x": 10, "y": 20, "w": 200, "h": 100 }
            }),
        );
    }
    s
}

fn effects(s: &Session, id: &str) -> (Option<Reflection>, Option<f32>) {
    match &s
        .course
        .slide("slide1")
        .expect("s")
        .object(id)
        .expect("o")
        .0
        .kind
    {
        ObjectKind::Shape {
            reflection,
            soft_edge,
            ..
        }
        | ObjectKind::Button {
            reflection,
            soft_edge,
            ..
        } => (reflection.clone(), *soft_edge),
        _ => (None, None),
    }
}

#[test]
fn set_effects_is_one_undo_step_for_shapes_and_buttons_and_null_clears() {
    let mut s = session();
    let before = s.course.clone();
    let out = ok(
        &mut s,
        "object.set_effects",
        json!({
            "slide": "slide1", "objects": ["box", "btn"],
            "reflection": { "size": 0.4, "opacity": 0.6, "gap": 5, "blur": 3 },
            "soft_edge": 12
        }),
    );
    assert_eq!(out["changed"], 2);
    for id in ["box", "btn"] {
        let (reflection, soft) = effects(&s, id);
        let r = reflection.expect("reflection");
        assert!((r.size - 0.4).abs() < 1e-6 && (r.gap - 5.0).abs() < 1e-6);
        assert_eq!(soft, Some(12.0));
    }
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
    ok(&mut s, "edit.redo", json!({}));
    ok(
        &mut s,
        "object.set_effects",
        json!({ "slide": "slide1", "objects": ["box", "btn"], "reflection": null, "soft_edge": null }),
    );
    assert_eq!(effects(&s, "box"), (None, None));
    assert_eq!(effects(&s, "btn"), (None, None));
}

#[test]
fn a_missing_field_is_left_alone_and_hostile_values_are_capped() {
    let mut s = session();
    ok(
        &mut s,
        "object.set_effects",
        json!({ "slide": "slide1", "object": "box", "soft_edge": 8 }),
    );
    ok(
        &mut s,
        "object.set_effects",
        json!({
            "slide": "slide1", "object": "box",
            "reflection": { "size": 1.0e30, "opacity": -4, "gap": 1.0e30, "blur": 1.0e30 }
        }),
    );
    let (reflection, soft) = effects(&s, "box");
    let r = reflection.expect("reflection");
    assert_eq!((r.size, r.opacity, r.gap, r.blur), (1.0, 0.0, 200.0, 50.0));
    assert_eq!(soft, Some(8.0));
    ok(
        &mut s,
        "object.set_effects",
        json!({ "slide": "slide1", "object": "box", "soft_edge": 1.0e30 }),
    );
    assert_eq!(effects(&s, "box").1, Some(200.0));
    ok(
        &mut s,
        "object.set_effects",
        json!({ "slide": "slide1", "object": "box", "soft_edge": 0 }),
    );
    assert_eq!(effects(&s, "box").1, None);
}

#[test]
fn pictures_and_other_kinds_are_refused_and_nothing_changes() {
    let mut s = session();
    let before = s.course.clone();
    for id in ["pic", "txt"] {
        let err = s
            .execute(
                "object.set_effects",
                &json!({ "slide": "slide1", "objects": ["box", id], "soft_edge": 5 }),
            )
            .expect_err("refused");
        assert!(err.to_string().contains(id), "{err}");
    }
    assert_eq!(s.course, before);
    assert!(
        s.execute(
            "object.set_effects",
            &json!({ "slide": "slide1", "object": "box" })
        )
        .is_err()
    );
}

#[test]
fn an_unchanged_value_adds_no_undo_step() {
    let mut s = session();
    ok(
        &mut s,
        "object.set_effects",
        json!({ "slide": "slide1", "object": "box", "soft_edge": 8 }),
    );
    let undo = s.undo_len();
    ok(
        &mut s,
        "object.set_effects",
        json!({ "slide": "slide1", "object": "box", "soft_edge": 8 }),
    );
    assert_eq!(s.undo_len(), undo);
}

#[test]
fn the_fields_survive_a_json_round_trip_and_are_omitted_when_unset() {
    let mut s = session();
    let plain = serde_json::to_string(&s.course).expect("json");
    assert!(!plain.contains("soft_edge"));
    ok(
        &mut s,
        "object.set_effects",
        json!({ "slide": "slide1", "object": "btn", "reflection": {}, "soft_edge": 6 }),
    );
    let text = serde_json::to_string(&s.course).expect("json");
    let back: coursecraft_course::Course = serde_json::from_str(&text).expect("load");
    assert_eq!(back, s.course);
    assert_eq!(effects(&s, "btn").1, Some(6.0));
}
