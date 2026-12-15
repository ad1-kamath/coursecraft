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

#[test]
fn m95_t6_layer_update_rejects_empty_whitespace_and_oversized_hidden_base_objects() {
    let mut s = Session::blank("HiddenBaseValidation");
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
            "hidden_base_objects": [obj_a],
        }),
    );

    // Empty entry must be rejected without modifying hidden_base_objects.
    assert!(
        s.execute(
            "layer.update",
            &json!({
                "slide": "slide1",
                "layer": lid,
                "hidden_base_objects": [""],
            }),
        )
        .is_err()
    );

    // Whitespace-only entry must be rejected without modifying hidden_base_objects.
    assert!(
        s.execute(
            "layer.update",
            &json!({
                "slide": "slide1",
                "layer": lid,
                "hidden_base_objects": ["   "],
            }),
        )
        .is_err()
    );

    // More than 500 entries must be rejected without modifying hidden_base_objects.
    let too_many: Vec<String> = (0..501).map(|i| format!("obj_{i}")).collect();
    assert!(
        s.execute(
            "layer.update",
            &json!({
                "slide": "slide1",
                "layer": lid,
                "hidden_base_objects": too_many,
            }),
        )
        .is_err()
    );

    let layer = s
        .course
        .slide("slide1")
        .expect("slide1")
        .layers
        .iter()
        .find(|l| l.id == lid)
        .expect("layer");
    assert_eq!(layer.hidden_base_objects, vec![obj_a]);
}

#[test]
fn m95_t6_layer_paste_bounds_and_preserves_hidden_base_objects() {
    let mut s = Session::blank("HiddenBasePaste");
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
            "hidden_base_objects": [obj_a],
        }),
    );

    let source_layer = s
        .course
        .slide("slide1")
        .expect("slide1")
        .layers
        .iter()
        .find(|l| l.id == lid)
        .expect("layer")
        .clone();

    // Valid paste preserves hidden_base_objects.
    let pasted_id = ok(
        &mut s,
        "layer.paste",
        json!({
            "slide": "slide1",
            "layer": serde_json::to_value(&source_layer).expect("serialize layer"),
        }),
    )["id"]
        .as_str()
        .expect("pasted layer id")
        .to_owned();
    let pasted_layer = s
        .course
        .slide("slide1")
        .expect("slide1")
        .layers
        .iter()
        .find(|l| l.id == pasted_id)
        .expect("pasted layer");
    assert_eq!(pasted_layer.hidden_base_objects, vec![obj_a]);

    // Hostile payload with 501 entries must be rejected.
    let mut too_many_layer = source_layer.clone();
    too_many_layer.hidden_base_objects = (0..501).map(|i| format!("obj_{i}")).collect();
    assert!(
        s.execute(
            "layer.paste",
            &json!({
                "slide": "slide1",
                "layer": serde_json::to_value(&too_many_layer).expect("serialize too_many_layer"),
            }),
        )
        .is_err()
    );

    // Hostile payload with an oversized string entry must be rejected.
    let mut huge_entry_layer = source_layer.clone();
    huge_entry_layer.hidden_base_objects = vec!["a".repeat(20_000)];
    assert!(
        s.execute(
            "layer.paste",
            &json!({
                "slide": "slide1",
                "layer": serde_json::to_value(&huge_entry_layer).expect("serialize huge_entry_layer"),
            }),
        )
        .is_err()
    );

    // Hostile payload with a blank entry must be rejected.
    let mut blank_entry_layer = source_layer;
    blank_entry_layer.hidden_base_objects = vec!["   ".to_owned()];
    assert!(
        s.execute(
            "layer.paste",
            &json!({
                "slide": "slide1",
                "layer": serde_json::to_value(&blank_entry_layer).expect("serialize blank_entry_layer"),
            }),
        )
        .is_err()
    );
}

#[test]
fn m95_t6_delta_tracks_hidden_base_objects_alongside_layer_object_edit() {
    let mut s = Session::blank("HiddenBaseDelta");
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
    let lid = ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "name": "Overlay" }),
    )["id"]
        .as_str()
        .expect("layer id")
        .to_owned();

    // Mutate BOTH layer.objects and layer.hidden_base_objects in a single
    // single-slide batch so delta::diff_single_layer_objects must consult
    // layer_metadata_eq rather than falling back due to identical objects.
    s.execute_batch(&[
        (
            "object.add".to_owned(),
            json!({
                "slide": "slide1",
                "layer": lid,
                "kind": rect_kind(),
                "frame": { "x": 120.0, "y": 80.0, "w": 90.0, "h": 50.0 },
            }),
        ),
        (
            "layer.update".to_owned(),
            json!({
                "slide": "slide1",
                "layer": lid,
                "hidden_base_objects": [obj_a],
            }),
        ),
    ])
    .expect("batch object.add + layer.update");

    let layer_after_batch = s
        .course
        .slide("slide1")
        .expect("slide1")
        .layers
        .iter()
        .find(|l| l.id == lid)
        .expect("layer");
    assert_eq!(layer_after_batch.objects.len(), 1);
    assert_eq!(layer_after_batch.hidden_base_objects, vec![obj_a.clone()]);

    s.undo().expect("undo batch");
    let layer_after_undo = s
        .course
        .slide("slide1")
        .expect("slide1")
        .layers
        .iter()
        .find(|l| l.id == lid)
        .expect("layer");
    assert!(layer_after_undo.objects.is_empty());
    assert!(layer_after_undo.hidden_base_objects.is_empty());

    s.redo().expect("redo batch");
    let layer_after_redo = s
        .course
        .slide("slide1")
        .expect("slide1")
        .layers
        .iter()
        .find(|l| l.id == lid)
        .expect("layer");
    assert_eq!(layer_after_redo.objects.len(), 1);
    assert_eq!(layer_after_redo.hidden_base_objects, vec![obj_a]);
}
