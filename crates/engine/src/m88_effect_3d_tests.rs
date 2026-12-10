//! The 3-D effect through `image.set_style` (pictures) and `object.set_effects` (shapes and
//! buttons) (M88 T5).

use coursecraft_course::{Effect3d, ObjectKind};
use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn session() -> Session {
    let mut s = Session::blank("3-D");
    for (id, kind) in [
        (
            "box",
            json!({ "type": "shape", "shape": "rectangle", "fill": "#336699" }),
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

fn effect(s: &Session, id: &str) -> Option<Effect3d> {
    match &s.course.slide("slide1")?.object(id)?.0.kind {
        ObjectKind::Shape { effect_3d, .. }
        | ObjectKind::Button { effect_3d, .. }
        | ObjectKind::Image { effect_3d, .. } => effect_3d.clone(),
        _ => None,
    }
}

#[test]
fn shapes_and_buttons_take_the_effect_in_one_undo_step() {
    let mut s = session();
    let before = s.course.clone();
    let out = ok(
        &mut s,
        "object.set_effects",
        json!({
            "slide": "slide1", "objects": ["box", "btn"],
            "effect_3d": { "rot_y": 30, "depth": 15, "bevel": { "profile": "round" } }
        }),
    );
    assert_eq!(out["changed"], 2);
    for id in ["box", "btn"] {
        let e = effect(&s, id).expect("effect");
        assert_eq!((e.rot_y, e.depth), (30.0, 15.0));
        assert!(e.bevel.is_some());
    }
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
    ok(&mut s, "edit.redo", json!({}));
    ok(
        &mut s,
        "object.set_effects",
        json!({ "slide": "slide1", "objects": ["box", "btn"], "effect_3d": null }),
    );
    assert_eq!(effect(&s, "box"), None);
}

#[test]
fn pictures_take_it_through_set_style_and_an_all_zero_value_clears_it() {
    let mut s = session();
    ok(
        &mut s,
        "image.set_style",
        json!({ "slide": "slide1", "object": "pic", "effect_3d": { "rot_x": 1.0e30 } }),
    );
    assert_eq!(effect(&s, "pic").expect("effect").rot_x, 80.0);
    ok(
        &mut s,
        "image.set_style",
        json!({ "slide": "slide1", "object": "pic", "effect_3d": { "rot_x": 0 } }),
    );
    assert_eq!(effect(&s, "pic"), None);
    // Nothing changed: no undo step.
    let out = ok(
        &mut s,
        "image.set_style",
        json!({ "slide": "slide1", "object": "pic", "effect_3d": null }),
    );
    assert_eq!(out["changed"], 0);
}

#[test]
fn refusals_change_nothing() {
    let mut s = session();
    let before = s.course.clone();
    for p in [
        json!({ "slide": "slide1", "objects": ["box", "pic"], "effect_3d": { "rot_y": 5 } }),
        json!({ "slide": "slide1", "object": "txt", "effect_3d": { "rot_y": 5 } }),
        json!({ "slide": "slide1", "object": "box", "effect_3d": { "rot_y": 5, "depth_color": "red" } }),
        json!({ "slide": "slide1", "object": "box", "effect_3d": { "spin": 5 } }),
    ] {
        assert!(s.execute("object.set_effects", &p).is_err(), "{p}");
    }
    assert!(
        s.execute(
            "image.set_style",
            &json!({ "slide": "slide1", "object": "box", "effect_3d": { "rot_y": 5 } })
        )
        .is_err()
    );
    assert_eq!(s.course, before);
}
