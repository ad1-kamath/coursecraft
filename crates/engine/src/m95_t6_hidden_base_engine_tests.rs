//! M95 T6: Engine support for `Layer.hidden_base_objects`.

use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn rect_kind() -> Json {
    json!({
        "type": "shape",
        "shape": "rectangle",
        "fill": "#3b82f6"
    })
}

#[test]
fn m95_t6_layer_update_sets_dedups_and_undoes_hidden_base_objects() {
    let mut s = Session::blank("HiddenBaseEngine");
    let obj_a = ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "kind": rect_kind(),
            "frame": { "x": 50.0, "y": 50.0, "w": 100.0, "h": 60.0 },
        }),
    )["id"]
        .as_str()
        .expect("obj_a id")
        .to_owned();
    let obj_b = ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "kind": rect_kind(),
            "frame": { "x": 200.0, "y": 50.0, "w": 100.0, "h": 60.0 },
        }),
    )["id"]
        .as_str()
        .expect("obj_b id")
        .to_owned();
    let lid = ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "name": "Overlay" }),
    )["id"]
        .as_str()
        .expect("layer id")
        .to_owned();

    ok(
        &mut s,
        "layer.update",
        json!({
            "slide": "slide1",
            "layer": lid,
            "hidden_base_objects": [obj_a, obj_b, obj_a],
        }),
    );

    let layer = s
        .course
        .slide("slide1")
        .expect("slide1")
        .layers
        .iter()
        .find(|l| l.id == lid)
        .expect("layer");
    assert_eq!(
        layer.hidden_base_objects,
        vec![obj_a.clone(), obj_b.clone()]
    );

    s.undo().expect("undo layer.update");
    let layer_after_undo = s
        .course
        .slide("slide1")
        .expect("slide1")
        .layers
        .iter()
        .find(|l| l.id == lid)
        .expect("layer");
    assert!(layer_after_undo.hidden_base_objects.is_empty());

    s.redo().expect("redo layer.update");
    let layer_after_redo = s
        .course
        .slide("slide1")
        .expect("slide1")
        .layers
        .iter()
        .find(|l| l.id == lid)
        .expect("layer");
    assert_eq!(layer_after_redo.hidden_base_objects, vec![obj_a, obj_b]);
}

#[test]
fn m95_t6_object_delete_cleans_and_slide_duplicate_remaps_hidden_base_objects() {
    let mut s = Session::blank("HiddenBaseCleanup");
    let obj_a = ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "kind": rect_kind(),
            "frame": { "x": 50.0, "y": 50.0, "w": 100.0, "h": 60.0 },
        }),
    )["id"]
        .as_str()
        .expect("obj_a id")
        .to_owned();
    let obj_b = ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "kind": rect_kind(),
            "frame": { "x": 200.0, "y": 50.0, "w": 100.0, "h": 60.0 },
        }),
    )["id"]
        .as_str()
        .expect("obj_b id")
        .to_owned();
    let lid = ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "name": "Overlay" }),
    )["id"]
        .as_str()
        .expect("layer id")
        .to_owned();

    ok(
        &mut s,
        "layer.update",
        json!({
            "slide": "slide1",
            "layer": lid,
            "hidden_base_objects": [obj_a, obj_b],
        }),
    );

    // Duplicate slide1 and verify the new slide's layer remaps hidden_base_objects
    // to the new slide's base object ids (distinct from slide1's ids).
    let dup_sid = ok(&mut s, "slide.duplicate", json!({ "slide": "slide1" }))["id"]
        .as_str()
        .expect("dup slide id")
        .to_owned();
    let dup_slide = s.course.slide(&dup_sid).expect("dup slide");
    let dup_base_ids: Vec<&str> = dup_slide.objects.iter().map(|o| o.id.as_str()).collect();
    assert_eq!(dup_slide.layers.len(), 1);
    let dup_hidden = &dup_slide.layers[0].hidden_base_objects;
    assert_eq!(dup_hidden.len(), 2);
    assert_ne!(dup_hidden[0], obj_a);
    assert_ne!(dup_hidden[1], obj_b);
    assert!(dup_base_ids.contains(&dup_hidden[0].as_str()));
    assert!(dup_base_ids.contains(&dup_hidden[1].as_str()));

    // Delete obj_a on slide1: removed from slide1's layer, restored on undo.
    ok(
        &mut s,
        "object.delete",
        json!({ "slide": "slide1", "object": obj_a }),
    );
    let layer_after_del = s
        .course
        .slide("slide1")
        .expect("slide1")
        .layers
        .iter()
        .find(|l| l.id == lid)
        .expect("layer");
    assert_eq!(layer_after_del.hidden_base_objects, vec![obj_b.clone()]);

    s.undo().expect("undo object.delete");
    let layer_after_undo = s
        .course
        .slide("slide1")
        .expect("slide1")
        .layers
        .iter()
        .find(|l| l.id == lid)
        .expect("layer");
    assert_eq!(layer_after_undo.hidden_base_objects, vec![obj_a, obj_b]);
}
