//! M89 T2: deleting a slide, scene, object or layer cleans every reference to it even when
//! the course already had an unrelated error, and deleted slide and scene ids are not reused.

use coursecraft_course::Trigger;
use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn trigger(v: Json) -> Trigger {
    serde_json::from_value(v).unwrap()
}

/// A trigger that is already an error: it sets a variable nobody defined.
fn broken_trigger() -> Trigger {
    trigger(json!({
        "when": { "event": "timeline_starts" },
        "action": { "action": "set_variable", "variable": "no_such_variable", "value": true }
    }))
}

fn jump_trigger(object: &str, slide: &str) -> Trigger {
    trigger(json!({
        "when": { "event": "click", "object": object },
        "action": { "action": "jump_to_slide", "target": { "id": slide } }
    }))
}

fn button(s: &mut Session, slide: &str, id: &str) {
    ok(
        s,
        "object.add",
        json!({ "slide": slide, "id": id,
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#ff0000" },
                "frame": { "x": 10, "y": 20, "w": 100, "h": 50 } }),
    );
}

/// slide1 (with `b1`) and slide2 in scene1, plus an unrelated validation error.
fn invalid_course() -> Session {
    let mut s = Session::blank("T2");
    ok(
        &mut s,
        "slide.add",
        json!({ "id": "slide2", "scene": "scene1", "after": "slide1" }),
    );
    button(&mut s, "slide1", "b1");
    let slide1 = s.course.slide_mut("slide1").unwrap();
    slide1.triggers.push(broken_trigger());
    slide1.triggers.push(jump_trigger("b1", "slide2"));
    s.valid_at_revision = None; // the course was edited by hand: forget the cached verdict
    assert!(!s.is_playable(), "the course must start out invalid");
    s
}

#[test]
fn slide_delete_cleans_triggers_when_the_course_was_already_invalid() {
    let mut s = invalid_course();
    ok(&mut s, "slide.delete", json!({ "slide": "slide2" }));
    let triggers = &s.course.slide("slide1").unwrap().triggers;
    assert_eq!(triggers.len(), 1, "only the unrelated broken trigger stays");
    assert_eq!(triggers[0], broken_trigger());
}

#[test]
fn slide_delete_cleans_lightbox_triggers_on_layers() {
    let mut s = invalid_course();
    ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "id": "pop" }),
    );
    s.course.slide_mut("slide1").unwrap().layers[0]
        .triggers
        .push(trigger(json!({
            "when": { "event": "timeline_starts" },
            "action": { "action": "lightbox_slide", "slide": "slide2" }
        })));
    ok(&mut s, "slide.delete", json!({ "slide": "slide2" }));
    assert!(
        s.course.slide("slide1").unwrap().layers[0]
            .triggers
            .is_empty()
    );
}

#[test]
fn scene_delete_cleans_triggers_when_the_course_was_already_invalid() {
    let mut s = invalid_course();
    ok(&mut s, "scene.add", json!({ "id": "sc2" }));
    ok(
        &mut s,
        "slide.add",
        json!({ "id": "slide3", "scene": "sc2" }),
    );
    let slide1 = s.course.slide_mut("slide1").unwrap();
    slide1.triggers.push(jump_trigger("b1", "slide3"));
    slide1.triggers.push(trigger(json!({
        "when": { "event": "click", "object": "b1" },
        "action": { "action": "jump_to_slide", "target": { "scene": "sc2" } }
    })));
    let before = s.course.slide("slide1").unwrap().triggers.len();
    ok(&mut s, "scene.delete", json!({ "scene": "sc2" }));
    let triggers = &s.course.slide("slide1").unwrap().triggers;
    assert_eq!(triggers.len(), before - 2);
    assert!(triggers.contains(&broken_trigger()));
}

#[test]
fn object_delete_cleans_triggers_when_the_course_was_already_invalid() {
    let mut s = invalid_course();
    ok(
        &mut s,
        "object.delete",
        json!({ "slide": "slide1", "object": "b1" }),
    );
    let triggers = &s.course.slide("slide1").unwrap().triggers;
    assert_eq!(
        triggers.len(),
        1,
        "the click trigger goes, the unrelated one stays"
    );
    assert!(triggers.contains(&broken_trigger()));
    assert!(
        triggers
            .iter()
            .all(|t| !format!("{t:?}").contains("\"b1\""))
    );
}

#[test]
fn object_delete_cleans_condition_and_target_references() {
    let mut s = invalid_course();
    button(&mut s, "slide1", "b2");
    let slide1 = s.course.slide_mut("slide1").unwrap();
    slide1.triggers.push(trigger(json!({
        "when": { "event": "timeline_ends" },
        "action": { "action": "play_media", "object": "b2" }
    })));
    slide1.triggers.push(trigger(json!({
        "when": { "event": "timeline_ends" },
        "action": { "action": "complete_course", "status": "completed" },
        "condition": { "object_state": { "object": "b2", "state": "Normal" } }
    })));
    let before = slide1.triggers.len();
    ok(
        &mut s,
        "object.delete",
        json!({ "slide": "slide1", "object": "b2" }),
    );
    assert_eq!(s.course.slide("slide1").unwrap().triggers.len(), before - 2);
}

#[test]
fn layer_delete_cleans_triggers_when_the_course_was_already_invalid() {
    let mut s = invalid_course();
    ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "id": "pop" }),
    );
    s.course
        .slide_mut("slide1")
        .unwrap()
        .triggers
        .push(trigger(json!({
            "when": { "event": "click", "object": "b1" },
            "action": { "action": "show_layer", "layer": "pop" }
        })));
    ok(
        &mut s,
        "layer.delete",
        json!({ "slide": "slide1", "layer": "pop" }),
    );
    let triggers = &s.course.slide("slide1").unwrap().triggers;
    assert!(
        triggers
            .iter()
            .all(|t| !format!("{t:?}").contains("\"pop\""))
    );
    assert!(triggers.contains(&broken_trigger()));
}

#[test]
fn a_new_slide_does_not_inherit_a_deleted_slides_id() {
    let mut s = Session::blank("Reuse");
    ok(
        &mut s,
        "slide.add",
        json!({ "id": "slide2", "scene": "scene1", "after": "slide1" }),
    );
    ok(&mut s, "slide.delete", json!({ "slide": "slide2" }));
    let added = ok(&mut s, "slide.add", json!({ "scene": "scene1" }));
    let new_id = added["id"]
        .as_str()
        .or(added["slide"].as_str())
        .unwrap()
        .to_owned();
    assert_ne!(new_id, "slide2", "a deleted slide's id must not come back");
    assert_ne!(new_id, "slide1");
}

#[test]
fn a_deleted_ids_stay_retired_across_save_and_load() {
    let mut s = Session::blank("Reuse");
    ok(
        &mut s,
        "slide.add",
        json!({ "id": "slide2", "scene": "scene1", "after": "slide1" }),
    );
    ok(&mut s, "slide.delete", json!({ "slide": "slide2" }));
    let json = serde_json::to_string(&s.course).unwrap();
    let course: coursecraft_course::Course = serde_json::from_str(&json).unwrap();
    let mut reloaded = Session::new(course);
    let added = ok(&mut reloaded, "slide.add", json!({ "scene": "scene1" }));
    let new_id = added["id"].as_str().or(added["slide"].as_str()).unwrap();
    assert_ne!(new_id, "slide2");
}

#[test]
fn a_deleted_scene_id_is_not_reused() {
    let mut s = Session::blank("Reuse");
    ok(&mut s, "scene.add", json!({}));
    let second = s.course.scenes[1].id.clone();
    ok(&mut s, "scene.delete", json!({ "scene": second }));
    ok(&mut s, "scene.add", json!({}));
    assert_ne!(s.course.scenes[1].id, second);
}

#[test]
fn a_course_that_never_deleted_anything_serialises_without_the_retired_list() {
    let s = Session::blank("Plain");
    let json = serde_json::to_string(&s.course).unwrap();
    assert!(!json.contains("retired_ids"), "{json}");
}

#[test]
fn undoing_a_slide_delete_still_works_with_the_retired_list() {
    let mut s = Session::blank("Undo");
    ok(
        &mut s,
        "slide.add",
        json!({ "id": "slide2", "scene": "scene1", "after": "slide1" }),
    );
    ok(&mut s, "slide.delete", json!({ "slide": "slide2" }));
    ok(&mut s, "edit.undo", json!({}));
    assert!(s.course.slide("slide2").is_some());
}

fn id_of(v: &Json) -> String {
    v["id"].as_str().expect("an id").to_owned()
}

#[test]
fn master_delete_unused_retires_the_ids_and_undo_restores_them() {
    let mut s = Session::blank("Reuse");
    let master = id_of(&ok(&mut s, "master.add", json!({})));
    ok(&mut s, "master.delete_unused", json!({}));
    assert!(s.course.masters.iter().all(|m| m.id != master));
    let again = id_of(&ok(&mut s, "master.add", json!({})));
    assert_ne!(again, master, "a deleted master's id must not come back");

    ok(&mut s, "master.delete_unused", json!({}));
    ok(&mut s, "edit.undo", json!({}));
    assert!(s.course.masters.iter().any(|m| m.id == again));
    assert!(!s.course.editor.retired_ids.contains(&again));
    assert!(s.course.editor.retired_ids.contains(&master));
}

#[test]
fn bank_delete_retires_its_slide_ids_and_undo_restores_them() {
    let mut s = Session::blank("Reuse");
    let bank = id_of(&ok(&mut s, "bank.create", json!({ "title": "B" })));
    let q = id_of(&ok(&mut s, "bank.add_question", json!({ "bank": bank })));
    ok(&mut s, "bank.delete", json!({ "bank": bank }));
    assert!(s.course.editor.retired_ids.contains(&q));
    let fresh = id_of(&ok(&mut s, "slide.add", json!({ "scene": "scene1" })));
    assert_ne!(fresh, q, "a deleted bank slide's id must not come back");

    ok(&mut s, "edit.undo", json!({}));
    ok(&mut s, "edit.undo", json!({}));
    assert!(s.course.banks.iter().any(|b| b.id == bank));
    assert!(!s.course.editor.retired_ids.contains(&q));
}

#[test]
fn template_delete_retires_the_id_and_undo_restores_it() {
    let mut s = Session::blank("Reuse");
    let template = id_of(&ok(&mut s, "template.save", json!({ "slide": "slide1" })));
    ok(&mut s, "template.delete", json!({ "template": template }));
    assert!(s.course.editor.retired_ids.contains(&template));
    let again = id_of(&ok(&mut s, "template.save", json!({ "slide": "slide1" })));
    assert_ne!(
        again, template,
        "a deleted template's id must not come back"
    );

    ok(&mut s, "edit.undo", json!({}));
    ok(&mut s, "edit.undo", json!({}));
    assert!(s.course.templates.iter().any(|t| t.id == template));
    assert!(!s.course.editor.retired_ids.contains(&template));
}
