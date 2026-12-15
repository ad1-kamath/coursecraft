//! M97 T1: dialog layer engine commands (`layer.update`, `layer.duplicate`,
//! `object.delete`).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::LayerPresentation;
use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn text_on_layer(s: &mut Session, layer: &str, id: &str, body: &str) {
    ok(
        s,
        "object.add",
        json!({
            "slide": "slide1",
            "layer": layer,
            "id": id,
            "kind": { "type": "text", "text": body },
            "frame": { "x": 10.0, "y": 10.0, "w": 200.0, "h": 40.0 }
        }),
    );
}

#[test]
fn m97_t1_layer_update_sets_and_undoes_dialog_fields() {
    let mut s = Session::blank("Dialog fields");
    ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "id": "l1", "name": "Dialog" }),
    );
    text_on_layer(&mut s, "l1", "title", "Hello");
    text_on_layer(&mut s, "l1", "body", "Details");

    let steps_before = s.undo_len();
    ok(
        &mut s,
        "layer.update",
        json!({
            "slide": "slide1",
            "layer": "l1",
            "presentation": "dialog",
            "dialog_label": "title",
            "dialog_description": "body"
        }),
    );
    assert_eq!(s.undo_len(), steps_before + 1, "one undo step");
    {
        let layer = s
            .course
            .slide("slide1")
            .unwrap()
            .layers
            .iter()
            .find(|l| l.id == "l1")
            .unwrap();
        assert_eq!(layer.presentation, LayerPresentation::Dialog);
        assert_eq!(layer.dialog_label.as_deref(), Some("title"));
        assert_eq!(layer.dialog_description.as_deref(), Some("body"));
    }

    s.undo().unwrap();
    {
        let layer = s
            .course
            .slide("slide1")
            .unwrap()
            .layers
            .iter()
            .find(|l| l.id == "l1")
            .unwrap();
        assert_eq!(layer.presentation, LayerPresentation::Standard);
        assert_eq!(layer.dialog_label, None);
        assert_eq!(layer.dialog_description, None);
    }

    s.redo().unwrap();
    let layer = s
        .course
        .slide("slide1")
        .unwrap()
        .layers
        .iter()
        .find(|l| l.id == "l1")
        .unwrap();
    assert_eq!(layer.presentation, LayerPresentation::Dialog);
    assert_eq!(layer.dialog_label.as_deref(), Some("title"));
    assert_eq!(layer.dialog_description.as_deref(), Some("body"));
}

#[test]
fn m97_t1_layer_update_null_clears_dialog_label_and_description() {
    let mut s = Session::blank("Dialog null");
    ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "id": "l1" }),
    );
    text_on_layer(&mut s, "l1", "title", "Hello");
    text_on_layer(&mut s, "l1", "body", "Details");
    ok(
        &mut s,
        "layer.update",
        json!({
            "slide": "slide1",
            "layer": "l1",
            "presentation": "dialog",
            "dialog_label": "title",
            "dialog_description": "body"
        }),
    );

    // Omitting both keys leaves the existing values untouched.
    ok(
        &mut s,
        "layer.update",
        json!({ "slide": "slide1", "layer": "l1", "name": "Renamed" }),
    );
    {
        let layer = s
            .course
            .slide("slide1")
            .unwrap()
            .layers
            .iter()
            .find(|l| l.id == "l1")
            .unwrap();
        assert_eq!(layer.dialog_label.as_deref(), Some("title"));
        assert_eq!(layer.dialog_description.as_deref(), Some("body"));
    }

    // `null` and an empty string both clear.
    ok(
        &mut s,
        "layer.update",
        json!({
            "slide": "slide1",
            "layer": "l1",
            "dialog_label": null,
            "dialog_description": ""
        }),
    );
    {
        let layer = s
            .course
            .slide("slide1")
            .unwrap()
            .layers
            .iter()
            .find(|l| l.id == "l1")
            .unwrap();
        assert_eq!(layer.dialog_label, None);
        assert_eq!(layer.dialog_description, None);
    }

    // Invalid types are rejected.
    for key in ["dialog_label", "dialog_description"] {
        let mut params = json!({ "slide": "slide1", "layer": "l1" });
        params[key] = json!(42);
        assert!(
            s.execute("layer.update", &params).is_err(),
            "{key}: {params}"
        );
    }
}

#[test]
fn m97_t1_layer_duplicate_remaps_dialog_label_and_description() {
    let mut s = Session::blank("Dialog duplicate");
    ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "id": "l1", "name": "Dialog" }),
    );
    text_on_layer(&mut s, "l1", "title", "Hello");
    text_on_layer(&mut s, "l1", "body", "Details");
    ok(
        &mut s,
        "layer.update",
        json!({
            "slide": "slide1",
            "layer": "l1",
            "presentation": "dialog",
            "dialog_label": "title",
            "dialog_description": "body"
        }),
    );

    let copy_id = ok(
        &mut s,
        "layer.duplicate",
        json!({ "slide": "slide1", "layer": "l1" }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(copy_id, "l1");

    let slide = s.course.slide("slide1").unwrap();
    let copy = slide
        .layers
        .iter()
        .find(|l| l.id == copy_id)
        .expect("duplicated layer");
    assert_eq!(copy.presentation, LayerPresentation::Dialog);
    let label = copy.dialog_label.as_deref().expect("copied label");
    let description = copy
        .dialog_description
        .as_deref()
        .expect("copied description");
    assert_ne!(label, "title");
    assert_ne!(description, "body");
    assert!(copy.objects.iter().any(|o| o.id == label));
    assert!(copy.objects.iter().any(|o| o.id == description));
    assert!(
        slide
            .layers
            .iter()
            .find(|l| l.id == "l1")
            .unwrap()
            .objects
            .iter()
            .all(|o| o.id != label && o.id != description)
    );
}

#[test]
fn m97_t1_object_delete_clears_dangling_dialog_refs() {
    let mut s = Session::blank("Dialog delete");
    ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "id": "l1" }),
    );
    text_on_layer(&mut s, "l1", "title", "Hello");
    text_on_layer(&mut s, "l1", "body", "Details");
    ok(
        &mut s,
        "layer.update",
        json!({
            "slide": "slide1",
            "layer": "l1",
            "presentation": "dialog",
            "dialog_label": "title",
            "dialog_description": "body"
        }),
    );

    // Deleting the label object clears only the label.
    ok(
        &mut s,
        "object.delete",
        json!({ "slide": "slide1", "object": "title" }),
    );
    {
        let layer = s
            .course
            .slide("slide1")
            .unwrap()
            .layers
            .iter()
            .find(|l| l.id == "l1")
            .unwrap();
        assert_eq!(layer.dialog_label, None);
        assert_eq!(layer.dialog_description.as_deref(), Some("body"));
    }
    s.undo().unwrap();
    {
        let layer = s
            .course
            .slide("slide1")
            .unwrap()
            .layers
            .iter()
            .find(|l| l.id == "l1")
            .unwrap();
        assert_eq!(layer.dialog_label.as_deref(), Some("title"));
        assert!(layer.objects.iter().any(|o| o.id == "title"));
    }

    // Deleting the description object clears only the description.
    ok(
        &mut s,
        "object.delete",
        json!({ "slide": "slide1", "object": "body" }),
    );
    {
        let layer = s
            .course
            .slide("slide1")
            .unwrap()
            .layers
            .iter()
            .find(|l| l.id == "l1")
            .unwrap();
        assert_eq!(layer.dialog_label.as_deref(), Some("title"));
        assert_eq!(layer.dialog_description, None);
    }
    s.undo().unwrap();
    let layer = s
        .course
        .slide("slide1")
        .unwrap()
        .layers
        .iter()
        .find(|l| l.id == "l1")
        .unwrap();
    assert_eq!(layer.dialog_description.as_deref(), Some("body"));
    assert!(layer.objects.iter().any(|o| o.id == "body"));
}
