//! `button.set_outline` (button borders) and `object.set_button_set` (selection groups), M88 T6.

use coursecraft_course::ObjectKind;
use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn session() -> Session {
    let mut s = Session::blank("Border");
    for (id, kind) in [
        ("a", json!({ "type": "button", "label": "A" })),
        ("b", json!({ "type": "button", "label": "B" })),
        (
            "box",
            json!({ "type": "shape", "shape": "rectangle", "fill": "#336699" }),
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

fn border(s: &Session, id: &str) -> Option<f32> {
    match &s.course.slide("slide1")?.object(id)?.0.kind {
        ObjectKind::Button { outline, .. } => outline.as_ref().map(|o| o.width),
        _ => None,
    }
}

fn set_of(s: &Session, id: &str) -> Option<String> {
    s.course.slide("slide1")?.object(id)?.0.button_set.clone()
}

#[test]
fn a_border_is_set_on_many_buttons_in_one_undo_step_and_cleared_with_null() {
    let mut s = session();
    let undo = s.undo_len();
    let out = ok(
        &mut s,
        "button.set_outline",
        json!({ "slide": "slide1", "objects": ["a", "b"],
            "outline": { "color": "#112233", "width": 3, "dash": "dash" } }),
    );
    assert_eq!(out["changed"], 2);
    assert_eq!(s.undo_len(), undo + 1);
    assert_eq!(border(&s, "a"), Some(3.0));
    assert_eq!(border(&s, "b"), Some(3.0));
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(border(&s, "a"), None);
    ok(&mut s, "edit.redo", json!({}));
    ok(
        &mut s,
        "button.set_outline",
        json!({ "slide": "slide1", "object": "a", "outline": null }),
    );
    assert_eq!(border(&s, "a"), None);
    assert_eq!(border(&s, "b"), Some(3.0));
}

#[test]
fn the_same_border_adds_no_undo_step() {
    let mut s = session();
    let p =
        json!({ "slide": "slide1", "object": "a", "outline": { "color": "#112233", "width": 3 } });
    ok(&mut s, "button.set_outline", p.clone());
    let undo = s.undo_len();
    let out = ok(&mut s, "button.set_outline", p);
    assert_eq!(out["changed"], 0);
    assert_eq!(s.undo_len(), undo);
}

#[test]
fn hostile_or_wrong_borders_are_refused_and_change_nothing() {
    let mut s = session();
    let undo = s.undo_len();
    for p in [
        json!({ "slide": "slide1", "object": "a" }),
        json!({ "slide": "slide1", "object": "a", "outline": { "color": "#000000", "width": 1.0e30 } }),
        json!({ "slide": "slide1", "object": "a", "outline": { "color": "#000000", "width": -2 } }),
        json!({ "slide": "slide1", "object": "a", "outline": { "color": "red", "width": 2 } }),
        json!({ "slide": "slide1", "object": "a", "outline": { "color": "#000000", "width": 2, "spin": 1 } }),
        // A shape in the list refuses the whole call.
        json!({ "slide": "slide1", "objects": ["a", "box"], "outline": { "color": "#000000", "width": 2 } }),
        json!({ "slide": "slide1", "object": "nope", "outline": null }),
    ] {
        assert!(s.execute("button.set_outline", &p).is_err(), "{p}");
    }
    assert_eq!(border(&s, "a"), None);
    assert_eq!(s.undo_len(), undo);
}

#[test]
fn a_selection_group_is_named_changed_and_left_in_one_undo_step() {
    let mut s = session();
    let undo = s.undo_len();
    let out = ok(
        &mut s,
        "object.set_button_set",
        json!({ "slide": "slide1", "objects": ["a", "b"], "button_set": "  tabs " }),
    );
    assert_eq!(out["changed"], 2);
    assert_eq!(out["button_set"], "tabs");
    assert_eq!(s.undo_len(), undo + 1);
    assert_eq!(set_of(&s, "a").as_deref(), Some("tabs"));
    assert_eq!(set_of(&s, "b").as_deref(), Some("tabs"));
    // Again: no step.
    ok(
        &mut s,
        "object.set_button_set",
        json!({ "slide": "slide1", "objects": ["a", "b"], "button_set": "tabs" }),
    );
    assert_eq!(s.undo_len(), undo + 1);
    // Leave the set with null; an empty name is the same.
    ok(
        &mut s,
        "object.set_button_set",
        json!({ "slide": "slide1", "object": "a", "button_set": null }),
    );
    ok(
        &mut s,
        "object.set_button_set",
        json!({ "slide": "slide1", "object": "b", "button_set": "   " }),
    );
    assert_eq!(set_of(&s, "a"), None);
    assert_eq!(set_of(&s, "b"), None);
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(set_of(&s, "b").as_deref(), Some("tabs"));
}

#[test]
fn a_selection_group_name_is_capped_and_needs_a_value() {
    let mut s = session();
    for p in [
        json!({ "slide": "slide1", "object": "a" }),
        json!({ "slide": "slide1", "object": "a", "button_set": 3 }),
        json!({ "slide": "slide1", "object": "a", "button_set": "x".repeat(65) }),
        json!({ "slide": "slide1", "object": "nope", "button_set": "x" }),
    ] {
        assert!(s.execute("object.set_button_set", &p).is_err(), "{p}");
    }
    assert_eq!(set_of(&s, "a"), None);
}
