use coursecraft_course::{Action, Event, Layer, ObjectKind, Severity, Trigger};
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
fn m95_t5_layer_paste_across_slides_assigns_all_new_ids_and_one_undo() {
    let mut s = Session::blank("LayerPaste");
    let slide2 = ok(&mut s, "slide.add", json!({ "title": "Slide 2" }))["id"]
        .as_str()
        .expect("slide2 id")
        .to_owned();
    let layer1 = ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "name": "Popup" }),
    )["id"]
        .as_str()
        .expect("layer1 id")
        .to_owned();

    let obj1 = ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "layer": layer1,
            "kind": rect_kind(),
            "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 60.0 },
        }),
    )["id"]
        .as_str()
        .expect("obj1 id")
        .to_owned();
    let obj2 = ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "layer": layer1,
            "kind": rect_kind(),
            "frame": { "x": 260.0, "y": 100.0, "w": 120.0, "h": 60.0 },
        }),
    )["id"]
        .as_str()
        .expect("obj2 id")
        .to_owned();

    let group1 = ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": [obj1, obj2] }),
    )["group"]
        .as_str()
        .expect("group1 id")
        .to_owned();

    let spotlight_kind = json!({
        "type": "spotlight",
        "targets": [obj1.clone()],
        "padding": 8.0
    });
    let spot1 = ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "layer": layer1,
            "kind": spotlight_kind,
        }),
    )["id"]
        .as_str()
        .expect("spot1 id")
        .to_owned();

    ok(
        &mut s,
        "trigger.add",
        json!({
            "slide": "slide1",
            "layer": layer1,
            "trigger": {
                "when": Event::Click { object: obj1.clone() },
                "action": Action::HideLayer { layer: Some(layer1.clone()) },
            },
        }),
    );

    let copied_layer: Layer = s
        .course
        .slide("slide1")
        .and_then(|slide| slide.layer(&layer1))
        .cloned()
        .expect("copied layer");

    let undo_before = s.undo_len();
    let res = ok(
        &mut s,
        "layer.paste",
        json!({
            "slide": slide2,
            "layer": copied_layer,
            "source_slide": "slide1",
        }),
    );
    assert_eq!(res["missing_triggers"], 0);
    let pasted_id = res["id"].as_str().expect("pasted layer id").to_owned();
    assert_ne!(pasted_id, layer1);
    assert_eq!(s.undo_len(), undo_before + 1);

    let target_slide = s.course.slide(&slide2).expect("slide2");
    let pasted = target_slide.layer(&pasted_id).expect("pasted layer");
    assert_eq!(pasted.name, "Popup");
    assert_eq!(pasted.objects.len(), 3);
    for obj in &pasted.objects {
        assert_ne!(obj.id, obj1);
        assert_ne!(obj.id, obj2);
        assert_ne!(obj.id, spot1);
        if let Some(g) = &obj.group {
            assert_ne!(g, &group1);
        }
    }

    let pasted_spot = pasted
        .objects
        .iter()
        .find(|o| matches!(o.kind, ObjectKind::Spotlight { .. }))
        .expect("pasted spotlight");
    let ObjectKind::Spotlight { targets, .. } = &pasted_spot.kind else {
        panic!("expected spotlight");
    };
    assert_eq!(targets.len(), 1);
    assert_ne!(targets[0], obj1);
    assert!(pasted.objects.iter().any(|o| o.id == targets[0]));

    assert_eq!(pasted.triggers.len(), 1);
    match &pasted.triggers[0] {
        Trigger {
            when: Event::Click { object },
            action: Action::HideLayer {
                layer: Some(target_layer),
            },
            ..
        } => {
            assert_ne!(object, &obj1);
            assert!(pasted.objects.iter().any(|o| o.id == *object));
            assert_eq!(target_layer, &pasted_id);
        }
        other => panic!("unexpected trigger after paste: {other:?}"),
    }

    ok(&mut s, "edit.undo", json!({}));
    assert!(
        s.course.slide(&slide2).expect("slide2").layers.is_empty(),
        "single undo should remove pasted layer"
    );
}

#[test]
fn m95_t5_layer_paste_keeps_triggers_pointing_at_missing_objects_and_counts_them() {
    let mut s = Session::blank("LayerPasteMissing");
    let base_obj = ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "kind": rect_kind(),
            "frame": { "x": 40.0, "y": 40.0, "w": 100.0, "h": 40.0 },
        }),
    )["id"]
        .as_str()
        .expect("base_obj id")
        .to_owned();
    let slide2 = ok(&mut s, "slide.add", json!({ "title": "Slide 2" }))["id"]
        .as_str()
        .expect("slide2 id")
        .to_owned();
    let layer1 = ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "name": "Notes" }),
    )["id"]
        .as_str()
        .expect("layer1 id")
        .to_owned();

    ok(
        &mut s,
        "trigger.add",
        json!({
            "slide": "slide1",
            "layer": layer1,
            "trigger": {
                "when": Event::Click { object: base_obj.clone() },
                "action": Action::HideLayer { layer: None },
            },
        }),
    );
    ok(
        &mut s,
        "trigger.add",
        json!({
            "slide": "slide1",
            "layer": layer1,
            "trigger": {
                "when": Event::HoverStart { object: base_obj.clone(), restore_on_end: false },
                "action": Action::HideLayer { layer: None },
            },
        }),
    );

    let copied_layer: Layer = s
        .course
        .slide("slide1")
        .and_then(|slide| slide.layer(&layer1))
        .cloned()
        .expect("copied layer");

    let res = ok(
        &mut s,
        "layer.paste",
        json!({
            "slide": slide2,
            "layer": copied_layer,
            "source_slide": "slide1",
        }),
    );
    assert_eq!(res["missing_triggers"], 2);
    let pasted_id = res["id"].as_str().expect("pasted layer id").to_owned();
    let pasted = s
        .course
        .slide(&slide2)
        .and_then(|slide| slide.layer(&pasted_id))
        .expect("pasted layer");
    assert_eq!(pasted.triggers.len(), 2, "both triggers must be kept");

    let issues = s.course.validate();
    let trigger_issues: Vec<_> = issues
        .iter()
        .filter(|issue| issue.path.contains("/layers/0/triggers/"))
        .collect();
    assert!(
        trigger_issues
            .iter()
            .any(|i| i.path.contains("/triggers/0")),
        "expected issue on trigger 0: {trigger_issues:?}"
    );
    assert!(
        trigger_issues
            .iter()
            .any(|i| i.path.contains("/triggers/1")),
        "expected issue on trigger 1: {trigger_issues:?}"
    );
}

#[test]
fn m95_t5_layer_paste_rejects_master_and_hostile_payloads() {
    let mut s = Session::blank("LayerPasteReject");
    let master_id = ok(&mut s, "master.add", json!({ "title": "Master" }))["id"]
        .as_str()
        .expect("master id")
        .to_owned();
    let layer1 = ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "name": "L1" }),
    )["id"]
        .as_str()
        .expect("layer1 id")
        .to_owned();
    let valid_layer: Layer = s
        .course
        .slide("slide1")
        .and_then(|slide| slide.layer(&layer1))
        .cloned()
        .expect("layer1");
    let rev_before = s.revision;

    assert!(
        s.execute(
            "layer.paste",
            &json!({ "slide": master_id, "layer": valid_layer }),
        )
        .is_err()
    );
    assert_eq!(s.revision, rev_before);

    let mut empty_name_layer = valid_layer.clone();
    empty_name_layer.name = "   ".to_owned();
    assert!(
        s.execute(
            "layer.paste",
            &json!({ "slide": "slide1", "layer": empty_name_layer }),
        )
        .is_err()
    );
    assert_eq!(s.revision, rev_before);

    let bad_frame_json = json!({
        "slide": "slide1",
        "layer": {
            "id": "layer_bad",
            "name": "Bad",
            "objects": [{
                "id": "obj_bad",
                "name": "Bad",
                "frame": { "x": 0.0, "y": 0.0, "w": 0.0, "h": 50.0 },
                "kind": rect_kind(),
            }]
        }
    });
    assert!(s.execute("layer.paste", &bad_frame_json).is_err());
    assert_eq!(s.revision, rev_before);
}

#[test]
fn m95_t5_layer_paste_ignores_trigger_warnings_in_missing_count() {
    let mut s = Session::blank("LayerPasteWarningOnly");
    let slide2 = ok(&mut s, "slide.add", json!({ "title": "Slide 2" }))["id"]
        .as_str()
        .expect("slide2 id")
        .to_owned();
    let layer1 = ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "name": "Timed" }),
    )["id"]
        .as_str()
        .expect("layer1 id")
        .to_owned();

    // TimelineReaches past the 5000 ms layer duration emits a Warning (not an Error).
    ok(
        &mut s,
        "trigger.add",
        json!({
            "slide": "slide1",
            "layer": layer1,
            "trigger": {
                "when": Event::TimelineReaches {
                    ms: 9000,
                    layer: Some(layer1.clone()),
                    cue: None,
                },
                "action": Action::HideLayer { layer: None },
            },
        }),
    );

    let copied_layer: Layer = s
        .course
        .slide("slide1")
        .and_then(|slide| slide.layer(&layer1))
        .cloned()
        .expect("copied layer");

    let res = ok(
        &mut s,
        "layer.paste",
        json!({
            "slide": slide2,
            "layer": copied_layer,
            "source_slide": "slide1",
        }),
    );
    assert_eq!(res["missing_triggers"], 0);
    assert!(s.course.is_playable());

    let warnings: Vec<_> = s
        .course
        .validate()
        .into_iter()
        .filter(|issue| {
            issue.severity == Severity::Warning
                && issue
                    .path
                    .contains("/scenes/0/slides/1/layers/0/triggers/0")
        })
        .collect();
    assert!(
        !warnings.is_empty(),
        "expected a trigger warning on the pasted layer to ensure warnings were tested"
    );
}

#[test]
fn m95_t5_layer_paste_rejects_non_trigger_errors_even_with_missing_triggers() {
    let mut s = Session::blank("LayerPasteCorruptPayload");
    assert!(s.course.is_playable());
    let rev_before = s.revision;

    let corrupt_payload = json!({
        "slide": "slide1",
        "layer": {
            "id": "layer_corrupt",
            "name": "Corrupt",
            "objects": [{
                "id": "obj_bad_color",
                "name": "Bad Color",
                "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 50.0 },
                "kind": {
                    "type": "shape",
                    "shape": "rectangle",
                    "fill": "#nothex"
                }
            }],
            "triggers": [{
                "when": Event::Click { object: "missing_btn".to_owned() },
                "action": Action::HideLayer { layer: None },
            }]
        }
    });

    assert!(
        s.execute("layer.paste", &corrupt_payload).is_err(),
        "layer.paste must reject non-trigger validation errors even when missing_triggers > 0"
    );
    assert_eq!(s.revision, rev_before);
    assert!(s.course.is_playable());
    assert!(s.course.slide("slide1").expect("slide1").layers.is_empty());
}
