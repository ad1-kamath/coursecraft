//! M97 T1: dialog layer engine commands (`layer.update`, `layer.duplicate`,
//! `object.delete`).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{FEEDBACK_LAYOUTS_ID, FeedbackKind, LayerPresentation};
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

#[test]
fn m97_t1_slide_duplicate_remaps_dialog_label_and_description() {
    let mut s = Session::blank("Slide duplicate dialog");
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

    let copy_slide_id = ok(&mut s, "slide.duplicate", json!({ "slide": "slide1" }))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(copy_slide_id, "slide1");

    let copied_slide = s.course.slide(&copy_slide_id).expect("duplicated slide");
    let copied_layer = copied_slide
        .layers
        .iter()
        .find(|l| l.name == "Dialog")
        .expect("duplicated dialog layer");
    assert_eq!(copied_layer.presentation, LayerPresentation::Dialog);
    let label = copied_layer
        .dialog_label
        .as_deref()
        .expect("remapped label");
    let description = copied_layer
        .dialog_description
        .as_deref()
        .expect("remapped description");
    assert_ne!(label, "title");
    assert_ne!(description, "body");
    assert!(copied_layer.objects.iter().any(|o| o.id == label));
    assert!(copied_layer.objects.iter().any(|o| o.id == description));
    assert!(s.course.first_error().is_none());
    let dialog_issues: Vec<_> = s
        .course
        .validate()
        .into_iter()
        .filter(|i| i.path.ends_with("/dialog_label") || i.path.ends_with("/dialog_description"))
        .collect();
    assert!(
        dialog_issues.is_empty(),
        "unexpected dialog validation issues: {dialog_issues:?}"
    );
}

#[test]
fn m97_t1_feedback_layout_copy_remaps_dialog_refs() {
    let mut s = Session::blank("Feedback layout dialog");
    ok(&mut s, "feedback_layouts.init", json!({}));

    let layout_title_id = s
        .course
        .feedback_layout(FeedbackKind::Correct)
        .and_then(|l| l.objects.first())
        .map(|o| o.id.clone())
        .expect("default correct layout object");
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": FEEDBACK_LAYOUTS_ID,
            "layer": "correct",
            "id": "layout_desc",
            "kind": { "type": "text", "text": "Great job!" },
            "frame": { "x": 10.0, "y": 60.0, "w": 200.0, "h": 40.0 }
        }),
    );
    ok(
        &mut s,
        "layer.update",
        json!({
            "slide": FEEDBACK_LAYOUTS_ID,
            "layer": "correct",
            "presentation": "dialog",
            "dialog_label": layout_title_id,
            "dialog_description": "layout_desc"
        }),
    );

    ok(
        &mut s,
        "question.insert",
        json!({ "slide": "slide1", "kind": "multiple_choice" }),
    );
    {
        let slide = s.course.slide("slide1").unwrap();
        let correct = slide
            .layers
            .iter()
            .find(|l| l.name == "Correct")
            .expect("generated Correct layer");
        assert_eq!(correct.presentation, LayerPresentation::Dialog);
        let label = correct.dialog_label.as_deref().expect("remapped label");
        let description = correct
            .dialog_description
            .as_deref()
            .expect("remapped description");
        assert_ne!(label, layout_title_id);
        assert_ne!(description, "layout_desc");
        assert!(correct.objects.iter().any(|o| o.id == label));
        assert!(correct.objects.iter().any(|o| o.id == description));
    }
    assert!(s.course.first_error().is_none());
    let dialog_issues: Vec<_> = s
        .course
        .validate()
        .into_iter()
        .filter(|i| i.path.ends_with("/dialog_label") || i.path.ends_with("/dialog_description"))
        .collect();
    assert!(
        dialog_issues.is_empty(),
        "unexpected dialog validation issues after question.insert: {dialog_issues:?}"
    );

    // Updating the layout and applying it to existing question slides remaps too.
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": FEEDBACK_LAYOUTS_ID,
            "layer": "correct",
            "id": "layout_desc_2",
            "kind": { "type": "text", "text": "Updated detail" },
            "frame": { "x": 10.0, "y": 110.0, "w": 200.0, "h": 40.0 }
        }),
    );
    ok(
        &mut s,
        "layer.update",
        json!({
            "slide": FEEDBACK_LAYOUTS_ID,
            "layer": "correct",
            "dialog_description": "layout_desc_2"
        }),
    );
    let applied = ok(
        &mut s,
        "feedback_layouts.apply",
        json!({ "kind": "correct" }),
    );
    assert_eq!(applied["changed"], json!(1));
    {
        let slide = s.course.slide("slide1").unwrap();
        let correct = slide
            .layers
            .iter()
            .find(|l| l.name == "Correct")
            .expect("applied Correct layer");
        assert_eq!(correct.presentation, LayerPresentation::Dialog);
        let label = correct.dialog_label.as_deref().expect("remapped label");
        let description = correct
            .dialog_description
            .as_deref()
            .expect("remapped description");
        assert_ne!(label, layout_title_id);
        assert_ne!(description, "layout_desc_2");
        assert!(correct.objects.iter().any(|o| o.id == label));
        assert!(correct.objects.iter().any(|o| o.id == description));
    }
    assert!(s.course.first_error().is_none());
    let dialog_issues: Vec<_> = s
        .course
        .validate()
        .into_iter()
        .filter(|i| i.path.ends_with("/dialog_label") || i.path.ends_with("/dialog_description"))
        .collect();
    assert!(
        dialog_issues.is_empty(),
        "unexpected dialog validation issues after feedback_layouts.apply: {dialog_issues:?}"
    );

    // Untouched dialog feedback layer still matches its layout under `same_design`
    // (verified via `question.delete`, which removes untouched feedback layers).
    ok(&mut s, "question.delete", json!({ "slide": "slide1" }));
    assert!(
        !s.course
            .slide("slide1")
            .unwrap()
            .layers
            .iter()
            .any(|l| l.name == "Correct"),
        "untouched dialog Correct layer should be recognized as matching the layout and removed"
    );

    // Changing a dialog ref on the slide's Correct layer makes it customized, so
    // `question.delete` keeps it.
    s.undo().unwrap();
    let correct_id = s
        .course
        .slide("slide1")
        .unwrap()
        .layers
        .iter()
        .find(|l| l.name == "Correct")
        .unwrap()
        .id
        .clone();
    ok(
        &mut s,
        "layer.update",
        json!({
            "slide": "slide1",
            "layer": correct_id,
            "dialog_description": null
        }),
    );
    ok(&mut s, "question.delete", json!({ "slide": "slide1" }));
    assert!(
        s.course
            .slide("slide1")
            .unwrap()
            .layers
            .iter()
            .any(|l| l.id == correct_id),
        "edited dialog Correct layer should be kept on question.delete"
    );
}
