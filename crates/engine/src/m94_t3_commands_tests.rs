//! M94 T3: DoubleClick & ClickOutside engine command tests (delete cleanup,
//! slide.duplicate, and object.paste remapping).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::Event;
use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

#[test]
fn m94_t3_object_delete_cleans_up_double_click_and_click_outside_triggers() {
    let mut s = Session::blank("Delete cleanup");
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "btn1",
            "kind": { "type": "button", "label": "Btn" },
            "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 40.0 }
        }),
    );
    ok(
        &mut s,
        "trigger.add",
        json!({
            "slide": "slide1",
            "trigger": {
                "when": { "event": "double_click", "object": "btn1" },
                "action": { "action": "complete_course", "status": "completed" }
            }
        }),
    );
    ok(
        &mut s,
        "trigger.add",
        json!({
            "slide": "slide1",
            "trigger": {
                "when": { "event": "click_outside", "object": "btn1" },
                "action": { "action": "complete_course", "status": "completed" }
            }
        }),
    );
    assert_eq!(s.course.slide("slide1").unwrap().triggers.len(), 2);

    ok(
        &mut s,
        "object.delete",
        json!({ "slide": "slide1", "object": "btn1" }),
    );
    let slide = s.course.slide("slide1").unwrap();
    assert!(slide.object("btn1").is_none());
    assert!(
        slide.triggers.is_empty(),
        "deleting btn1 should remove DoubleClick and ClickOutside triggers"
    );
}

#[test]
fn m94_t3_slide_duplicate_and_object_paste_remap_both_events() {
    let mut s = Session::blank("Duplicate and paste");
    ok(
        &mut s,
        "slide.add",
        json!({ "id": "slide2", "title": "S2" }),
    );
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "btn1",
            "kind": { "type": "button", "label": "Btn" },
            "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 40.0 }
        }),
    );
    ok(
        &mut s,
        "trigger.add",
        json!({
            "slide": "slide1",
            "trigger": {
                "when": { "event": "double_click", "object": "btn1" },
                "action": { "action": "complete_course", "status": "completed" }
            }
        }),
    );
    ok(
        &mut s,
        "trigger.add",
        json!({
            "slide": "slide1",
            "trigger": {
                "when": { "event": "click_outside", "object": "btn1" },
                "action": { "action": "complete_course", "status": "completed" }
            }
        }),
    );

    // 1. slide.duplicate remaps DoubleClick and ClickOutside to the duplicated object id.
    let dup = ok(&mut s, "slide.duplicate", json!({ "slide": "slide1" }));
    let dup_sid = dup["id"].as_str().unwrap().to_owned();
    let dup_slide = s.course.slide(&dup_sid).unwrap();
    let dup_btn_id = dup_slide.objects[0].id.clone();
    assert_ne!(dup_btn_id, "btn1");
    assert!(
        dup_slide
            .triggers
            .iter()
            .any(|t| { matches!(&t.when, Event::DoubleClick { object } if object == &dup_btn_id) })
    );
    assert!(
        dup_slide.triggers.iter().any(|t| {
            matches!(&t.when, Event::ClickOutside { object } if object == &dup_btn_id)
        })
    );

    // 2. object.paste onto slide2 remaps DoubleClick and ClickOutside to the pasted object id.
    let slide1 = s.course.slide("slide1").unwrap();
    let paste_objs: Vec<_> = slide1
        .objects
        .iter()
        .map(|o| serde_json::to_value(o).unwrap())
        .collect();
    let paste_triggers: Vec<_> = slide1
        .triggers
        .iter()
        .map(|t| serde_json::to_value(t).unwrap())
        .collect();
    let pasted = ok(
        &mut s,
        "object.paste",
        json!({
            "slide": "slide2",
            "source_slide": "slide1",
            "objects": paste_objs,
            "triggers": paste_triggers
        }),
    );
    let pasted_id = pasted["id"].as_str().unwrap().to_owned();
    let slide2 = s.course.slide("slide2").unwrap();
    assert!(
        slide2
            .triggers
            .iter()
            .any(|t| { matches!(&t.when, Event::DoubleClick { object } if object == &pasted_id) })
    );
    assert!(
        slide2
            .triggers
            .iter()
            .any(|t| { matches!(&t.when, Event::ClickOutside { object } if object == &pasted_id) })
    );
}
