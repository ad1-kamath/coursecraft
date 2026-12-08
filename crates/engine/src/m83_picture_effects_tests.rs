//! Reflection and soft edge through `image.set_style`, and `shape.change_kind`.

use coursecraft_course::{ObjectKind, ShapeKind};
use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn session() -> Session {
    let mut s = Session::blank("Effects");
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1", "id": "pic",
            "kind": { "type": "image", "src": "media/pic.png", "alt": "A picture" },
            "frame": { "x": 10, "y": 20, "w": 200, "h": 100 }
        }),
    );
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1", "id": "box",
            "kind": {
                "type": "shape", "shape": "rounded_rectangle", "fill": "#336699",
                "outline": { "color": "#FF0000", "width": 3 },
                "adjust": [0.3],
                "text": { "text": "Hello" }
            },
            "frame": { "x": 300, "y": 40, "w": 160, "h": 90 }
        }),
    );
    ok(
        &mut s,
        "object.set_shadow",
        json!({
            "slide": "slide1", "object": "box",
            "shadow": { "color": "#00000080", "offset_x": 2, "offset_y": 2, "blur": 4 }
        }),
    );
    s
}

fn effects(s: &Session) -> (Option<coursecraft_course::Reflection>, Option<f32>) {
    match &s
        .course
        .slide("slide1")
        .expect("s")
        .object("pic")
        .expect("p")
        .0
        .kind
    {
        ObjectKind::Image {
            reflection,
            soft_edge,
            ..
        } => (reflection.clone(), *soft_edge),
        _ => (None, None),
    }
}

#[test]
fn reflection_and_soft_edge_are_one_undo_step_and_null_clears() {
    let mut s = session();
    let before = s.course.clone();
    ok(
        &mut s,
        "image.set_style",
        json!({
            "slide": "slide1", "object": "pic",
            "reflection": { "size": 0.4, "opacity": 0.6, "gap": 5, "blur": 3 },
            "soft_edge": 12
        }),
    );
    let (reflection, soft) = effects(&s);
    let reflection = reflection.expect("reflection");
    assert!((reflection.size - 0.4).abs() < 1e-6 && (reflection.gap - 5.0).abs() < 1e-6);
    assert_eq!(soft, Some(12.0));
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
    ok(&mut s, "edit.redo", json!({}));
    ok(
        &mut s,
        "image.set_style",
        json!({ "slide": "slide1", "object": "pic", "reflection": null, "soft_edge": null }),
    );
    assert_eq!(effects(&s), (None, None));
}

#[test]
fn hostile_values_are_capped_and_zero_soft_edge_clears() {
    let mut s = session();
    ok(
        &mut s,
        "image.set_style",
        json!({
            "slide": "slide1", "object": "pic",
            "reflection": { "size": 1.0e30, "opacity": -4, "gap": 1.0e30, "blur": 1.0e30 },
            "soft_edge": 1.0e30
        }),
    );
    let (reflection, soft) = effects(&s);
    let r = reflection.expect("reflection");
    assert_eq!((r.size, r.opacity, r.gap, r.blur), (1.0, 0.0, 200.0, 50.0));
    assert_eq!(soft, Some(200.0));
    ok(
        &mut s,
        "image.set_style",
        json!({ "slide": "slide1", "object": "pic", "soft_edge": 0 }),
    );
    assert_eq!(effects(&s).1, None);
}

#[test]
fn other_fields_survive_an_effect_change() {
    let mut s = session();
    ok(
        &mut s,
        "image.set_style",
        json!({ "slide": "slide1", "object": "pic", "shape": "ellipse", "soft_edge": 5 }),
    );
    ok(
        &mut s,
        "image.set_style",
        json!({ "slide": "slide1", "object": "pic", "reflection": { "size": 0.5 } }),
    );
    match &s
        .course
        .slide("slide1")
        .expect("s")
        .object("pic")
        .expect("p")
        .0
        .kind
    {
        ObjectKind::Image {
            shape, soft_edge, ..
        } => {
            assert_eq!(*shape, Some(ShapeKind::Ellipse));
            assert_eq!(*soft_edge, Some(5.0));
        }
        _ => panic!("not an image"),
    }
}

#[test]
fn change_kind_keeps_the_format_and_resets_adjust_in_one_step() {
    let mut s = session();
    let before = s.course.clone();
    let result = ok(
        &mut s,
        "shape.change_kind",
        json!({ "slide": "slide1", "object": "box", "shape": "ellipse" }),
    );
    assert_eq!(result["changed"], 1);
    let object = &s
        .course
        .slide("slide1")
        .expect("s")
        .object("box")
        .expect("b")
        .0;
    assert_eq!(object.frame.w, 160.0);
    assert!(object.shadow.is_some());
    match &object.kind {
        ObjectKind::Shape {
            shape,
            fill,
            outline,
            text,
            adjust,
            ..
        } => {
            assert_eq!(*shape, ShapeKind::Ellipse);
            assert_eq!(fill.0, "#336699");
            assert!(outline.is_some() && text.is_some());
            assert!(adjust.is_empty());
        }
        _ => panic!("not a shape"),
    }
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
}

#[test]
fn change_kind_to_the_same_kind_is_no_undo_step_and_wrong_targets_are_refused() {
    let mut s = session();
    let result = ok(
        &mut s,
        "shape.change_kind",
        json!({ "slide": "slide1", "object": "box", "shape": "rounded_rectangle" }),
    );
    assert_eq!(result["changed"], 0);
    assert!(
        s.execute(
            "shape.change_kind",
            &json!({ "slide": "slide1", "object": "pic", "shape": "ellipse" })
        )
        .is_err()
    );
    // A shape holding text cannot become a line.
    assert!(
        s.execute(
            "shape.change_kind",
            &json!({ "slide": "slide1", "object": "box", "shape": "line" })
        )
        .is_err()
    );
}
