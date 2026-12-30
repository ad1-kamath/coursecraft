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

#[test]
fn moving_keep_with_next_block_up_and_swapping_two_kept_blocks() {
    // [a, [b (keep_with_next), c], d] -> move b up => [[b, c], a, d]
    let mut b = text_object("b", 140.0);
    b["phone"] = json!({ "keep_with_next": true });
    let mut session = Session::new(course(json!([
        text_object("a", 40.0),
        b,
        text_object("c", 240.0),
        text_object("d", 340.0)
    ])));
    assert_eq!(
        block_order(&session),
        [vec!["a"], vec!["b", "c"], vec!["d"]]
    );
    session
        .execute(
            "object.phone_move",
            &json!({ "slide": "s1", "object": "b", "direction": "up" }),
        )
        .expect("move [b, c] up past a");
    assert_eq!(
        block_order(&session),
        [vec!["b", "c"], vec!["a"], vec!["d"]]
    );
    // Only a needs a place (3).
    assert_eq!(order(&session, "a"), Some(3));
    assert_eq!(order(&session, "b"), None);
    assert_eq!(order(&session, "c"), None);
    assert_eq!(order(&session, "d"), None);
    session.execute("edit.undo", &json!({})).expect("undo");
    assert_eq!(
        block_order(&session),
        [vec!["a"], vec!["b", "c"], vec!["d"]]
    );

    // [[a (keep), b], [c (keep), d]] -> move a down => [[c, d], [a, b]]
    let mut a = text_object("a", 40.0);
    a["phone"] = json!({ "keep_with_next": true });
    let mut c = text_object("c", 240.0);
    c["phone"] = json!({ "keep_with_next": true });
    let mut session = Session::new(course(json!([
        a,
        text_object("b", 140.0),
        c,
        text_object("d", 340.0)
    ])));
    assert_eq!(block_order(&session), [vec!["a", "b"], vec!["c", "d"]]);
    session
        .execute(
            "object.phone_move",
            &json!({ "slide": "s1", "object": "a", "direction": "down" }),
        )
        .expect("swap two kept blocks");
    assert_eq!(block_order(&session), [vec!["c", "d"], vec!["a", "b"]]);
    session.execute("edit.undo", &json!({})).expect("undo");
    assert_eq!(block_order(&session), [vec!["a", "b"], vec!["c", "d"]]);
}

#[test]
fn moving_on_layer_that_hides_base_objects_ignores_hidden_base() {
    let c: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "phone-move-layer",
        "title": "Phone move layer",
        "slide_size": { "w": 1280, "h": 720 },
        "player": { "phone_layout": "column" },
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [
                    text_object("b1", 40.0),
                    text_object("b2", 150.0),
                    text_object("b3", 200.0)
                ],
                "layers": [{
                    "id": "layer1",
                    "name": "Layer 1",
                    "hide_base_objects": true,
                    "objects": [
                        text_object("l1", 100.0),
                        text_object("l2", 300.0),
                        text_object("l3", 400.0)
                    ]
                }]
            }]
        }]
    }))
    .expect("valid course");
    let mut session = Session::new(c);
    // l1 is already at the top of the visible column because layer1 hides base objects.
    let top = session
        .execute(
            "object.phone_move",
            &json!({ "slide": "s1", "object": "l1", "direction": "up", "layer": "layer1" }),
        )
        .expect_err("l1 is already at top when base is hidden");
    assert!(matches!(top, EngineError::BadParams { .. }), "{top:?}");

    session
        .execute(
            "object.phone_move",
            &json!({ "slide": "s1", "object": "l1", "direction": "down", "layer": "layer1" }),
        )
        .expect("move l1 down one block");
    let slide = session.course.slide("s1").expect("s1");
    let plan = coursecraft_course::phone_plan(&session.course, slide, &["layer1"], &|object| {
        let is_base = slide.objects.iter().any(|b| b.id == object.id);
        !is_base && object.start_state() != "hidden"
    });
    let ids: Vec<Vec<String>> = plan.blocks.into_iter().map(|b| b.objects).collect();
    assert_eq!(ids, [vec!["l2"], vec!["l1"], vec!["l3"]]);
}

#[test]
fn moving_inner_block_inside_a_card_keeps_the_card_in_place() {
    let mut session = Session::new(course(json!([
        text_object("o1", 20.0),
        text_object("o2", 90.0),
        {
            "id": "card_bg",
            "name": "Card",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#eeeeee" },
            "frame": { "x": 60.0, "y": 180.0, "w": 600.0, "h": 300.0 }
        },
        text_object("t1", 210.0),
        text_object("t2", 310.0)
    ])));
    let slide = session.course.slide("s1").unwrap();
    let before = coursecraft_course::phone_plan_at_rest(&session.course, slide, &[]);
    assert_eq!(before.blocks.len(), 3, "o1, o2, card: {before:?}");
    assert_eq!(before.blocks[2].objects, vec!["card_bg"]);
    assert_eq!(
        before.blocks[2]
            .inner
            .iter()
            .map(|b| b.objects.clone())
            .collect::<Vec<_>>(),
        vec![vec!["t1"], vec!["t2"]]
    );

    session
        .execute(
            "object.phone_move",
            &json!({ "slide": "s1", "object": "t2", "direction": "up" }),
        )
        .expect("move t2 up inside card");
    let slide = session.course.slide("s1").unwrap();
    let after = coursecraft_course::phone_plan_at_rest(&session.course, slide, &[]);
    assert_eq!(
        after
            .blocks
            .iter()
            .map(|b| b.objects.clone())
            .collect::<Vec<_>>(),
        vec![vec!["o1"], vec!["o2"], vec!["card_bg"]],
        "the card stays at index 2"
    );
    assert_eq!(
        after.blocks[2]
            .inner
            .iter()
            .map(|b| b.objects.clone())
            .collect::<Vec<_>>(),
        vec![vec!["t2"], vec!["t1"]],
        "t2 moved above t1 inside the card"
    );
}

#[test]
fn moving_rejects_feedback_layouts_and_components_but_works_on_bank_slides() {
    let c: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "phone-move-kinds",
        "title": "Phone move kinds",
        "slide_size": { "w": 1280, "h": 720 },
        "player": { "phone_layout": "column" },
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [text_object("a", 40.0)]
            }]
        }],
        "banks": [{
            "id": "bank1",
            "title": "Bank 1",
            "slides": [{
                "id": "bs1",
                "title": "Bank Slide 1",
                "duration_ms": 5000,
                "objects": [text_object("ba", 40.0), text_object("bb", 140.0)]
            }]
        }],
        "feedback_layouts": {
            "id": "fb1",
            "title": "Feedback Master",
            "duration_ms": 5000,
            "objects": [text_object("fa", 40.0), text_object("fb", 140.0)]
        },
        "components": [{
            "id": "comp1",
            "title": "Component 1",
            "duration_ms": 5000,
            "objects": [text_object("ca", 40.0), text_object("cb", 140.0)]
        }]
    }))
    .expect("valid course");
    let mut session = Session::new(c);
    let fb_err = session
        .execute(
            "object.phone_move",
            &json!({ "slide": "fb1", "object": "fb", "direction": "up" }),
        )
        .expect_err("feedback layouts has no phone column");
    assert!(
        matches!(fb_err, EngineError::BadParams { .. }),
        "{fb_err:?}"
    );

    let comp_err = session
        .execute(
            "object.phone_move",
            &json!({ "slide": "comp1", "object": "cb", "direction": "up" }),
        )
        .expect_err("component has no phone column");
    assert!(
        matches!(comp_err, EngineError::BadParams { .. }),
        "{comp_err:?}"
    );

    session
        .execute(
            "object.phone_move",
            &json!({ "slide": "bs1", "object": "bb", "direction": "up" }),
        )
        .expect("bank slide moves in phone column");
    let bank_slide = session.course.slide("bs1").unwrap();
    let ids: Vec<Vec<String>> =
        coursecraft_course::phone_plan_at_rest(&session.course, bank_slide, &[])
            .blocks
            .into_iter()
            .map(|b| b.objects)
            .collect();
    assert_eq!(ids, [vec!["bb"], vec!["ba"]]);
}
