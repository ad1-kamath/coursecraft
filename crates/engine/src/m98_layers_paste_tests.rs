//! M98: Regression tests for `layer.paste` and `layer.duplicate`
//! (findings H2, M11, M12, M14).

use coursecraft_course::{
    Action, ConnectorStyle, Event, FEEDBACK_LAYOUTS_ID, Glue, Layer, MAX_JAVASCRIPT_BYTES,
    ObjectKind, Severity, Trigger, Value, VarOp,
};
use coursecraft_logic::{Input, Player};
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

fn layer_json(name: &str) -> Json {
    json!({
        "id": "l_clip",
        "name": name,
        "duration_ms": 5000
    })
}

#[test]
fn m98_h2_layer_paste_and_duplicate_keep_external_drag_targets_and_connector_glue() {
    let mut s = Session::blank("H2");
    let slide2 = ok(&mut s, "slide.add", json!({ "title": "Slide 2" }))["id"]
        .as_str()
        .expect("slide2 id")
        .to_owned();
    let base1 = ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "base1",
            "kind": rect_kind(),
            "frame": { "x": 40.0, "y": 40.0, "w": 100.0, "h": 60.0 },
        }),
    )["id"]
        .as_str()
        .expect("base1 id")
        .to_owned();
    let layer1 = ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "name": "Interactive" }),
    )["id"]
        .as_str()
        .expect("layer1 id")
        .to_owned();
    let drop_on_layer = ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "layer": layer1,
            "kind": rect_kind(),
            "frame": { "x": 300.0, "y": 40.0, "w": 100.0, "h": 60.0 },
        }),
    )["id"]
        .as_str()
        .expect("drop_on_layer id")
        .to_owned();
    let item1 = ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "layer": layer1,
            "kind": rect_kind(),
            "frame": { "x": 160.0, "y": 200.0, "w": 80.0, "h": 50.0 },
        }),
    )["id"]
        .as_str()
        .expect("item1 id")
        .to_owned();

    // Make item1 draggable to both base1 (external) and drop_on_layer (internal).
    {
        let slide = &mut s.course.scenes[0].slides[0];
        let layer = slide
            .layers
            .iter_mut()
            .find(|l| l.id == layer1)
            .expect("layer1");
        let item = layer
            .objects
            .iter_mut()
            .find(|o| o.id == item1)
            .expect("item1");
        item.drag = Some(
            serde_json::from_value(json!({
                "targets": [base1, drop_on_layer],
            }))
            .expect("drag spec"),
        );
    }

    // Add a connector glued to base1 (external) and drop_on_layer (internal).
    let conn1 = ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "layer": layer1,
            "kind": {
                "type": "path",
                "points": [{ "x": 0.0, "y": 0.5 }, { "x": 1.0, "y": 0.5 }],
                "connector": ConnectorStyle::Straight,
                "start_glue": Glue { object: base1.clone(), site: 1 },
                "end_glue": Glue { object: drop_on_layer.clone(), site: 3 },
                "outline": { "color": "#111827", "width": 2.0 },
            },
            "frame": { "x": 140.0, "y": 60.0, "w": 160.0, "h": 20.0 },
        }),
    )["id"]
        .as_str()
        .expect("conn1 id")
        .to_owned();
    assert!(!conn1.is_empty());

    // Verify real connector state on a layer: internal end_glue is remapped to the layer's
    // copied drop target, while cross-owner start_glue to base1 is detached by connector
    // re-routing per the same-owner rule in docs/spec/course-model.md.
    let assert_layer_refs = |layer: &Layer, expected_external_target: &str| {
        let drag = layer
            .objects
            .iter()
            .find_map(|o| o.drag.as_ref())
            .expect("layer drag");
        assert_eq!(drag.targets.len(), 2);
        assert_eq!(drag.targets[0], expected_external_target);
        assert_ne!(drag.targets[1], drop_on_layer);
        let copied_drop_id = drag.targets[1].as_str();
        assert!(
            layer.objects.iter().any(|o| o.id == copied_drop_id),
            "remapped internal drag target {copied_drop_id:?} must exist on layer"
        );
        let path = layer
            .objects
            .iter()
            .find_map(|o| match &o.kind {
                ObjectKind::Path { path } => Some(path),
                _ => None,
            })
            .expect("layer connector");
        assert!(
            path.start_glue.is_none(),
            "cross-owner start_glue to base1 must be detached by connector re-routing"
        );
        assert_eq!(
            path.end_glue.as_ref().map(|g| g.object.as_str()),
            Some(copied_drop_id),
            "internal end_glue must be preserved and remapped to the copied drop target"
        );
    };

    let mut snapshot = s.course.scenes[0].slides[0]
        .layers
        .iter()
        .find(|l| l.id == layer1)
        .expect("layer1")
        .clone();
    // Simulate a clipboard layer carrying an unrouted cross-owner start_glue alongside
    // the internal end_glue so layer.paste exercises rerouting end-to-end.
    for obj in &mut snapshot.objects {
        if let ObjectKind::Path { path } = &mut obj.kind {
            path.start_glue = Some(Glue {
                object: base1.clone(),
                site: 1,
            });
        }
    }

    // 1. layer.duplicate keeps "base1" drag target, remaps internal drop target & end_glue,
    //    and detaches cross-owner start_glue.
    let dup_id = ok(
        &mut s,
        "layer.duplicate",
        json!({ "slide": "slide1", "layer": layer1 }),
    )["id"]
        .as_str()
        .expect("dup_id")
        .to_owned();
    let dup_layer = s.course.scenes[0].slides[0]
        .layers
        .iter()
        .find(|l| l.id == dup_id)
        .expect("dup_layer");
    assert_layer_refs(dup_layer, &base1);

    // 2. Same-slide layer.paste keeps "base1" drag target, remaps internal drop target & end_glue,
    //    and detaches cross-owner start_glue via connector re-routing.
    let same_id = ok(
        &mut s,
        "layer.paste",
        json!({ "slide": "slide1", "layer": snapshot, "source_slide": "slide1" }),
    )["id"]
        .as_str()
        .expect("same_id")
        .to_owned();
    let same_layer = s.course.scenes[0].slides[0]
        .layers
        .iter()
        .find(|l| l.id == same_id)
        .expect("same_layer");
    assert_layer_refs(same_layer, &base1);

    // 3. Cross-slide layer.paste onto slide2 keeps external "base1" drag target (flagged by
    //    validation), remaps internal drop target & end_glue, and detaches cross-owner start_glue.
    let cross_id = ok(
        &mut s,
        "layer.paste",
        json!({ "slide": slide2, "layer": snapshot, "source_slide": "slide1" }),
    )["id"]
        .as_str()
        .expect("cross_id")
        .to_owned();
    let cross_layer = s.course.scenes[0].slides[1]
        .layers
        .iter()
        .find(|l| l.id == cross_id)
        .expect("cross_layer");
    assert_layer_refs(cross_layer, &base1);
    let issues = s.course.validate();
    assert!(issues.iter().any(|i| {
        i.severity == Severity::Error
            && i.path.contains("/slides/1/")
            && i.message.contains("target \"base1\" is not on slide")
    }));
}

#[test]
fn m98_m11_layer_paste_rejects_non_missing_ref_trigger_errors() {
    let mut s = Session::blank("M11");

    let mut bad_url_layer: Layer = serde_json::from_value(layer_json("Bad URL")).expect("layer");
    bad_url_layer.triggers.push(Trigger {
        when: Event::TimelineStarts { layer: None },
        action: Action::OpenUrl {
            url: "javascript:alert(1)".to_owned(),
        },
        condition: None,
        disabled: false,
    });
    let err = s
        .execute(
            "layer.paste",
            &json!({ "slide": "slide1", "layer": bad_url_layer }),
        )
        .expect_err("javascript: open_url must be rejected");
    assert!(err.to_string().contains("open_url") || err.to_string().contains("javascript"));

    let mut big_js_layer: Layer = serde_json::from_value(layer_json("Big JS")).expect("layer");
    big_js_layer.triggers.push(Trigger {
        when: Event::TimelineStarts { layer: None },
        action: Action::RunJavaScript {
            code: "a".repeat(MAX_JAVASCRIPT_BYTES + 1),
        },
        condition: None,
        disabled: false,
    });
    let err = s
        .execute(
            "layer.paste",
            &json!({ "slide": "slide1", "layer": big_js_layer }),
        )
        .expect_err("oversized run_javascript must be rejected");
    assert!(!err.to_string().is_empty());

    // Non-timer variables starting with "Timer." (and empty timer ids) must be rejected.
    let mut bogus_timer_layer: Layer =
        serde_json::from_value(layer_json("Bogus Timer")).expect("layer");
    bogus_timer_layer.triggers.push(Trigger {
        when: Event::TimelineStarts { layer: None },
        action: Action::SetVariable {
            variable: "Timer.bogus".to_owned(),
            op: VarOp::Assign,
            value: Some(Value::Number(1.0).into()),
        },
        condition: None,
        disabled: false,
    });
    let err = s
        .execute(
            "layer.paste",
            &json!({ "slide": "slide1", "layer": bogus_timer_layer }),
        )
        .expect_err("non-timer Timer.bogus variable must be rejected");
    assert!(err.to_string().contains("Timer.bogus"));

    let mut empty_timer_layer: Layer =
        serde_json::from_value(layer_json("Empty Timer")).expect("layer");
    empty_timer_layer.triggers.push(Trigger {
        when: Event::VariableChanges {
            variable: "Timer..Remaining".to_owned(),
        },
        action: Action::HideLayer { layer: None },
        condition: None,
        disabled: false,
    });
    let err = s
        .execute(
            "layer.paste",
            &json!({ "slide": "slide1", "layer": empty_timer_layer }),
        )
        .expect_err("empty timer id Timer..Remaining must be rejected");
    assert!(err.to_string().contains("Timer..Remaining"));

    // Genuine missing slide-local reference is still accepted and counted.
    let mut missing_ref_layer: Layer =
        serde_json::from_value(layer_json("Missing Ref")).expect("layer");
    missing_ref_layer.triggers.push(Trigger {
        when: Event::Click {
            object: "missing_obj".to_owned(),
        },
        action: Action::HideLayer { layer: None },
        condition: None,
        disabled: false,
    });
    let res = ok(
        &mut s,
        "layer.paste",
        json!({ "slide": "slide1", "layer": missing_ref_layer }),
    );
    assert_eq!(res["missing_triggers"], 1);

    // Genuine slide-local timer remaining variable is also accepted as a missing trigger.
    let mut missing_timer_layer: Layer =
        serde_json::from_value(layer_json("Missing Timer")).expect("layer");
    missing_timer_layer.triggers.push(Trigger {
        when: Event::VariableChanges {
            variable: "Timer.missing_timer.Remaining".to_owned(),
        },
        action: Action::HideLayer { layer: None },
        condition: None,
        disabled: false,
    });
    let res = ok(
        &mut s,
        "layer.paste",
        json!({ "slide": "slide1", "layer": missing_timer_layer }),
    );
    assert_eq!(res["missing_triggers"], 1);
}

#[test]
fn m98_m12_layer_paste_rejects_bad_colour_even_after_earlier_missing_trigger() {
    let mut s = Session::blank("M12");
    let mut missing_ref_layer: Layer =
        serde_json::from_value(layer_json("Missing Ref")).expect("layer");
    missing_ref_layer.triggers.push(Trigger {
        when: Event::Click {
            object: "missing_obj".to_owned(),
        },
        action: Action::HideLayer { layer: None },
        condition: None,
        disabled: false,
    });
    let res = ok(
        &mut s,
        "layer.paste",
        json!({ "slide": "slide1", "layer": missing_ref_layer }),
    );
    assert_eq!(res["missing_triggers"], 1);
    assert!(!s.is_playable());

    let mut bad_colour_layer = layer_json("Bad Colour");
    bad_colour_layer["objects"] = json!([{
        "id": "s1",
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#nothex" },
        "frame": { "x": 20.0, "y": 20.0, "w": 100.0, "h": 50.0 }
    }]);
    let count_before = s.course.scenes[0].slides[0].layers.len();
    let err = s
        .execute(
            "layer.paste",
            &json!({ "slide": "slide1", "layer": bad_colour_layer }),
        )
        .expect_err("bad fill color must still be rejected when course is already invalid");
    assert!(err.to_string().contains("#nothex"));
    assert_eq!(s.course.scenes[0].slides[0].layers.len(), count_before);
}

#[test]
fn m98_m12_layer_paste_rejects_feedback_layouts_even_when_course_is_invalid() {
    let mut s = Session::blank("M12 Feedback Layouts");
    ok(&mut s, "feedback_layouts.init", json!({}));

    // Make the course invalid via an earlier missing-trigger paste on slide1.
    let mut missing_ref_layer: Layer =
        serde_json::from_value(layer_json("Missing Ref")).expect("layer");
    missing_ref_layer.triggers.push(Trigger {
        when: Event::Click {
            object: "missing_obj".to_owned(),
        },
        action: Action::HideLayer { layer: None },
        condition: None,
        disabled: false,
    });
    let res = ok(
        &mut s,
        "layer.paste",
        json!({ "slide": "slide1", "layer": missing_ref_layer }),
    );
    assert_eq!(res["missing_triggers"], 1);
    assert!(!s.is_playable());

    let fl_count_before = s
        .course
        .feedback_layouts
        .as_ref()
        .expect("feedback_layouts")
        .layers
        .len();
    let err = s
        .execute(
            "layer.paste",
            &json!({ "slide": FEEDBACK_LAYOUTS_ID, "layer": layer_json("Extra") }),
        )
        .expect_err(
            "layer.paste onto feedback_layouts must be rejected even when course is invalid",
        );
    assert!(err.to_string().contains("/feedback_layouts/layers/"));
    assert_eq!(
        s.course
            .feedback_layouts
            .as_ref()
            .expect("feedback_layouts")
            .layers
            .len(),
        fl_count_before
    );
}

#[test]
fn m98_m14_layer_paste_clears_cross_slide_hidden_base_and_dedupes_same_slide() {
    let mut s = Session::blank("M14");
    let slide2 = ok(&mut s, "slide.add", json!({ "title": "Slide 2" }))["id"]
        .as_str()
        .expect("slide2 id")
        .to_owned();

    // Both slides have a base object with id "b1".
    for sid in ["slide1", slide2.as_str()] {
        ok(
            &mut s,
            "object.add",
            json!({
                "slide": sid,
                "id": "b1",
                "kind": rect_kind(),
                "frame": { "x": 40.0, "y": 40.0, "w": 100.0, "h": 60.0 },
            }),
        );
    }

    let mut src_layer = layer_json("Layer 1");
    src_layer["hidden_base_objects"] = json!(["b1", "b1"]);

    // Same-slide paste dedupes ["b1", "b1"] -> ["b1"].
    let same_id = ok(
        &mut s,
        "layer.paste",
        json!({ "slide": "slide1", "layer": src_layer, "source_slide": "slide1" }),
    )["id"]
        .as_str()
        .expect("same_id")
        .to_owned();
    let same_layer = s.course.scenes[0].slides[0]
        .layers
        .iter()
        .find(|l| l.id == same_id)
        .expect("same_layer");
    assert_eq!(same_layer.hidden_base_objects, vec!["b1"]);

    // Cross-slide paste from slide1 to slide2 clears hidden_base_objects.
    let cross_id = ok(
        &mut s,
        "layer.paste",
        json!({ "slide": slide2, "layer": src_layer, "source_slide": "slide1" }),
    )["id"]
        .as_str()
        .expect("cross_id")
        .to_owned();
    let cross_layer = s.course.scenes[0].slides[1]
        .layers
        .iter()
        .find(|l| l.id == cross_id)
        .expect("cross_layer");
    assert!(cross_layer.hidden_base_objects.is_empty());

    // Verify in Player on slide2: showing the pasted layer does not hide b1, and clicking b1 works.
    ok(
        &mut s,
        "trigger.add",
        json!({
            "slide": slide2,
            "trigger": {
                "when": Event::Click { object: "b1".to_owned() },
                "action": Action::HideLayer { layer: Some(cross_id.clone()) },
            },
        }),
    );
    ok(
        &mut s,
        "trigger.add",
        json!({
            "slide": slide2,
            "trigger": {
                "when": Event::TimelineStarts { layer: None },
                "action": Action::ShowLayer { layer: cross_id.clone() },
            },
        }),
    );
    let mut player = Player::new(&s.course).expect("player");
    player.handle(&Input::Start);
    player.handle(&Input::Next);
    assert_eq!(player.state().slide, 1);
    assert!(player.state().visible_layers.contains(&cross_id));
    assert!(!player.base_object_hidden("b1"));
    player.handle(&Input::Click {
        object: "b1".to_owned(),
    });
    assert!(!player.state().visible_layers.contains(&cross_id));
}
