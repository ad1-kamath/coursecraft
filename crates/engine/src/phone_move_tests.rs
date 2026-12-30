//! `object.phone_move`: one block up or down in the phone column, giving places
//! only to as many objects as it needs, one undo step each.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::Course;
use serde_json::json;

use crate::{EngineError, Session};

fn text_object(id: &str, y: f32) -> serde_json::Value {
    json!({
        "id": id,
        "name": id,
        "kind": {
            "type": "text",
            "text": id,
            "style": { "size": 20.0 }
        },
        "frame": { "x": 80.0, "y": y, "w": 400.0, "h": 50.0 }
    })
}

fn course(objects: serde_json::Value) -> Course {
    serde_json::from_value(json!({
        "schema_version": 1,
        "id": "phone-move",
        "title": "Phone move",
        "slide_size": { "w": 1280, "h": 720 },
        "player": { "phone_layout": "column" },
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": objects
            }]
        }]
    }))
    .expect("valid course")
}

fn session() -> Session {
    Session::new(course(json!([
        text_object("a", 40.0),
        text_object("b", 140.0),
        text_object("c", 240.0)
    ])))
}

fn order(session: &Session, id: &str) -> Option<u16> {
    session
        .course
        .slide("s1")
        .and_then(|slide| slide.object(id))
        .and_then(|(object, _)| object.phone)
        .and_then(|phone| phone.order)
}

fn block_order(session: &Session) -> Vec<Vec<String>> {
    let slide = session.course.slide("s1").expect("s1");
    coursecraft_course::phone_plan_at_rest(&session.course, slide, &[])
        .blocks
        .into_iter()
        .map(|block| block.objects)
        .collect()
}

#[test]
fn moving_up_sets_one_place_and_undoes_in_one_step() {
    let mut session = session();
    session
        .execute(
            "object.phone_move",
            &json!({ "slide": "s1", "object": "b", "direction": "up" }),
        )
        .expect("move b up");
    assert_eq!(order(&session, "a"), None);
    assert_eq!(order(&session, "b"), Some(1));
    assert_eq!(order(&session, "c"), None);
    assert_eq!(block_order(&session), [vec!["b"], vec!["a"], vec!["c"]]);

    session.execute("edit.undo", &json!({})).expect("undo");
    assert_eq!(order(&session, "b"), None);
    assert_eq!(block_order(&session), [vec!["a"], vec!["b"], vec!["c"]]);

    session.execute("edit.redo", &json!({})).expect("redo");
    assert_eq!(order(&session, "b"), Some(1));
    assert_eq!(block_order(&session), [vec!["b"], vec!["a"], vec!["c"]]);
}

#[test]
fn moving_down_moves_exactly_one_block_then_back_up_needs_no_place() {
    let mut session = session();
    session
        .execute(
            "object.phone_move",
            &json!({ "slide": "s1", "object": "a", "direction": "down" }),
        )
        .expect("move a down");
    assert_eq!(order(&session, "a"), Some(2));
    assert_eq!(order(&session, "b"), None);
    assert_eq!(order(&session, "c"), None);
    assert_eq!(block_order(&session), [vec!["b"], vec!["a"], vec!["c"]]);

    session
        .execute(
            "object.phone_move",
            &json!({ "slide": "s1", "object": "a", "direction": "up" }),
        )
        .expect("move a back up");
    assert_eq!(order(&session, "a"), None);
    assert_eq!(order(&session, "b"), None);
    assert_eq!(order(&session, "c"), None);
    assert_eq!(block_order(&session), [vec!["a"], vec!["b"], vec!["c"]]);
}

#[test]
fn moving_a_block_kept_with_the_next_keeps_it_together() {
    let mut session = session();
    session
        .execute(
            "object.update",
            &json!({
                "slide": "s1",
                "object": "a",
                "phone": { "keep_with_next": true }
            }),
        )
        .expect("keep a with b");
    session
        .execute(
            "object.phone_move",
            &json!({ "slide": "s1", "object": "a", "direction": "down" }),
        )
        .expect("move a and b down");
    assert_eq!(block_order(&session), [vec!["c"], vec!["a", "b"]]);
    let a = session
        .course
        .slide("s1")
        .and_then(|slide| slide.object("a"))
        .and_then(|(object, _)| object.phone)
        .expect("a phone settings");
    assert!(a.keep_with_next);
}

#[test]
fn moving_changes_only_the_objects_that_need_a_place() {
    let mut session = session();
    session
        .execute(
            "object.update",
            &json!({
                "slide": "s1",
                "object": "c",
                "phone": { "hide": true, "keep_with_next": true }
            }),
        )
        .expect("hide c on phones");
    session
        .execute(
            "object.phone_move",
            &json!({ "slide": "s1", "object": "b", "direction": "up" }),
        )
        .expect("move b up");
    let c = session
        .course
        .slide("s1")
        .and_then(|slide| slide.object("c"))
        .and_then(|(object, _)| object.phone)
        .expect("c keeps its phone settings");
    assert!(c.hide);
    assert!(c.keep_with_next);
    assert_eq!(c.order, None);
    assert_eq!(order(&session, "a"), None);
    assert_eq!(order(&session, "b"), Some(1));
}

#[test]
fn moving_rejects_wrong_and_extreme_parameters() {
    let mut session = session();
    let before = session.course.clone();

    let wrong = session
        .execute(
            "object.phone_move",
            &json!({ "slide": "s1", "object": "b", "direction": "sideways" }),
        )
        .expect_err("wrong direction");
    assert!(matches!(wrong, EngineError::BadParams { .. }), "{wrong:?}");

    let missing_slide = session
        .execute(
            "object.phone_move",
            &json!({ "slide": "nope", "object": "b", "direction": "up" }),
        )
        .expect_err("missing slide");
    assert!(
        matches!(missing_slide, EngineError::NotFound(_)),
        "{missing_slide:?}"
    );

    let missing_object = session
        .execute(
            "object.phone_move",
            &json!({ "slide": "s1", "object": "nope", "direction": "up" }),
        )
        .expect_err("missing object");
    assert!(
        matches!(missing_object, EngineError::NotFound(_)),
        "{missing_object:?}"
    );

    let missing_layer = session
        .execute(
            "object.phone_move",
            &json!({ "slide": "s1", "object": "b", "direction": "up", "layer": "nope" }),
        )
        .expect_err("missing layer");
    assert!(
        matches!(missing_layer, EngineError::NotFound(_)),
        "{missing_layer:?}"
    );

    let top = session
        .execute(
            "object.phone_move",
            &json!({ "slide": "s1", "object": "a", "direction": "up" }),
        )
        .expect_err("already at top");
    assert!(matches!(top, EngineError::BadParams { .. }), "{top:?}");

    let bottom = session
        .execute(
            "object.phone_move",
            &json!({ "slide": "s1", "object": "c", "direction": "down" }),
        )
        .expect_err("already at bottom");
    assert!(
        matches!(bottom, EngineError::BadParams { .. }),
        "{bottom:?}"
    );

    session
        .execute(
            "object.update",
            &json!({ "slide": "s1", "object": "b", "phone": { "hide": true } }),
        )
        .expect("hide on phones");
    let hidden = session
        .execute(
            "object.phone_move",
            &json!({ "slide": "s1", "object": "b", "direction": "up" }),
        )
        .expect_err("hidden object");
    assert!(
        matches!(hidden, EngineError::BadParams { .. }),
        "{hidden:?}"
    );

    assert_eq!(session.course.slide("s1").unwrap().objects.len(), 3);
    // Only the successful hide changed the course; the failed moves did not.
    let mut expected = before;
    expected
        .slide_mut("s1")
        .unwrap()
        .objects
        .iter_mut()
        .find(|object| object.id == "b")
        .unwrap()
        .phone = Some(coursecraft_course::PhoneObject {
        hide: true,
        keep_with_next: false,
        order: None,
    });
    assert_eq!(session.course, expected);
}
